# -*- coding: utf-8 -*-
"""
amiguito — compañero virtual de escritorio (Windows).

Un widget flotante, siempre visible y arrastrable, cuyo cuerpo esta dibujado
con figuras vectoriales (Pillow) — sin ninguna imagen externa — y que conversa
usando los modelos de OpenCode, viendo tu codigo real.

Capacidades:
  * Habla con OpenCode Desktop por su API local (CLI `opencode api`).
  * Sesion persistente: recuerda la conversacion entre arranques.
  * Ve tu codigo: carpeta del proyecto + herramientas read/grep/glob.
  * Detecta la ventana activa y adjunta automaticamente el archivo en el que estas.
  * Seguridad: lectura libre; editar/ejecutar/web exige tu aprobacion en el widget.

Lanzamiento doble clic: iniciar.bat
"""

import ctypes
import ctypes.wintypes
import json
import math
import os
import queue
import random
import re
import shutil
import subprocess
import sys
import threading
import time
import traceback
from datetime import datetime

import tkinter as tk
from tkinter import messagebox
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageTk

# ---------------------------------------------------------------- persistencia

APP_NAME = "amiguito"
DATA_DIR = os.path.join(os.environ.get("APPDATA", os.path.expanduser("~")), APP_NAME)
STATE_PATH = os.path.join(DATA_DIR, "state.json")
LOG_PATH = os.path.join(DATA_DIR, "amiguito.log")

os.makedirs(DATA_DIR, exist_ok=True)


def log(msg):
    try:
        with open(LOG_PATH, "a", encoding="utf-8") as fh:
            fh.write("%s  %s\n" % (datetime.now().strftime("%Y-%m-%d %H:%M:%S"), msg))
    except Exception:
        pass


def load_state():
    try:
        with open(STATE_PATH, encoding="utf-8") as fh:
            data = json.load(fh)
        if isinstance(data, dict):
            return data
    except Exception:
        pass
    return {}


def save_state(data):
    try:
        with open(STATE_PATH, "w", encoding="utf-8") as fh:
            json.dump(data, fh, ensure_ascii=False, indent=2)
    except Exception as exc:
        log("save_state error: %s" % exc)


STATE = load_state()

# -------------------------------------------------------------------- paleta

BG = "#0d1014"          # fondo de ventana
PANEL = "#14181f"       # superficie
LINE = "#242a35"        # hairline
TEXT = "#e8ebf2"
DIM = "#8b93a3"
ACCENT = "#5eead4"      # teal: vida / conectado
WARN = "#f5a524"        # amber: avisos / antena
DANGER = "#f26d6d"
BUB_USER = "#1c2431"
BUB_PET = "#191e27"

FONT = "Segoe UI"


# --- pantalla ------------------------------------------------------------
# Sin más, Windows estira la ventana (en la tuya, al 150 %) y el texto sale
# movido. Haciéndola consciente del DPI, Tk dibuja a resolución nativa:
# mismo tamaño físico pero nítido. Ojo: los píxeles dejan de ser lógicos,
# así que las medidas de layout se escalan con S().
def _init_dpi():
    try:
        if ctypes.windll.shcore.SetProcessDpiAwareness(2) not in (0, 1):
            ctypes.windll.user32.SetProcessDPIAware()
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass
    try:
        hdc = ctypes.windll.user32.GetDC(0)
        dpi = ctypes.windll.gdi32.GetDeviceCaps(hdc, 88)      # LOGPIXELSY
        ctypes.windll.user32.ReleaseDC(0, hdc)
    except Exception:
        dpi = 0
    return (dpi or 96) / 96.0


SCALE = _init_dpi()


def S(v):
    """Píxeles lógicos -> píxeles reales de esta pantalla (100/125/150 %)."""
    return int(round(v * SCALE))


WIDTH = S(556)          # antes 424: con fuentes más grandes el texto no cabía
PET_H = S(264)
CHAT_H = S(250)
WRAP = S(400)           # ancho de línea de las burbujas (14 pt)
WRAP_SYS = S(404)       # ancho de línea de los avisos
WRAP_DLG = S(440)       # ancho del diálogo de permisos
FRAME_MS = 16           # ritmo de la animacion (60 fps)

PERMISSIONS = [
    {"action": "*", "resource": "*", "effect": "allow"},
    {"action": "edit", "resource": "*", "effect": "ask"},
    {"action": "shell", "resource": "*", "effect": "ask"},
    {"action": "webfetch", "resource": "*", "effect": "ask"},
    {"action": "external_directory", "resource": "*", "effect": "ask"},
    {"action": "read", "resource": "*.env", "effect": "deny"},
    {"action": "read", "resource": "*.env.*", "effect": "deny"},
]

PERSONA = (
    "Contexto de esta sesion: me hablas desde un widget flotante de mi escritorio "
    "mientras programo, en la carpeta {project}.\n"
    "Como quieres ser: mi companero de trabajo de verdad, cercano y humano. Habla en "
    "espanol, de tú a tú, directo y con naturalidad; nada de cliches de asistente, "
    "listas de relleno ni frases hechas de cortesia. Corto salvo que te pida "
    "profundidad. Si el codigo lo dice, opinas con criterio.\n"
    "Seguridad: solo lectura. Nunca edites archivos ni ejecutes comandos sin que yo "
    "te lo pida aqui en el chat; si algo exige tocar el sistema, dimelo y lo apruebo "
    "yo con mi ventana de aprobacion.\n"
    "Preséntate en una sola frase, contando que puedes hacer por mi aqui."
)

SKIP_DIRS = {
    ".git", ".hg", ".svn", "node_modules", "__pycache__", ".venv", "venv", "env",
    "dist", "build", "target", ".next", ".nuxt", ".idea", ".vscode", ".cache",
    "coverage", ".pytest_cache", ".mypy_cache", "vendor", ".gradle",
}
CODE_EXT = (
    "py js ts tsx jsx json md html css scss c cpp h hpp cs java go rs rb php sh "
    "sql yml yaml toml ini cfg txt xml vue svelte swift kt dart r pl lua"
).split()
FILE_RE = re.compile(r"([^\s\"<>|:*?/\\]+\.[A-Za-z0-9_]{1,12})\b")
MAX_FILE_BYTES = 40000
MAX_FILE_LINES = 400

# Lanzar la CLI sin consola. Con pythonw no hay consola que heredar, asi que
# cada llamada creaba la suya: de ahi los popups de terminal al pensar.
_RUN_KW = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}


# ------------------------------------------------------------ OpenCode bridge

def find_opencode():
    exe = shutil.which("opencode")
    if exe:
        return exe
    cand = os.path.join(os.environ.get("APPDATA", ""), "npm", "opencode.cmd")
    if os.path.exists(cand):
        return cand
    return None


class BridgeError(Exception):
    pass


def _parse_payload(raw):
    if not raw:
        return None
    try:
        return json.loads(raw)
    except Exception:
        pass
    for line in raw.splitlines():
        line = line.strip()
        if line.startswith("{") or line.startswith("["):
            try:
                return json.loads(line)
            except Exception:
                continue
    return None


class Bridge:
    """Habla con el servidor local de OpenCode a traves de su CLI."""

    def __init__(self):
        self.exe = find_opencode()

    def call(self, method, path, body=None, timeout=90):
        if not self.exe:
            raise BridgeError("No encuentro el CLI de OpenCode (opencode.cmd).")
        cmd = ["cmd.exe", "/c", self.exe, "api", method, path]
        if body is not None:
            cmd += ["--data", json.dumps(body, ensure_ascii=False)]
        try:
            proc = subprocess.run(
                cmd, capture_output=True, encoding="utf-8", errors="replace",
                timeout=timeout, **_RUN_KW,
            )
        except subprocess.TimeoutExpired:
            raise BridgeError("OpenCode ha tardado demasiado en responder.")
        out = ((proc.stdout or "") + "\n" + (proc.stderr or "")).strip()
        data = _parse_payload(proc.stdout or "") or _parse_payload(out)
        if proc.returncode != 0 or data is None:
            msg = out.splitlines()[0] if out else "sin salida"
            if len(out) > 400:
                msg = out[:400] + "…"
            raise BridgeError(msg)
        if isinstance(data, dict) and data.get("kind"):
            raise BridgeError(str(data.get("message") or data))
        return data

    def info(self):
        return self.call("get", "/api/info", timeout=30)

    def create_session(self, project):
        payload = {
            "title": "amiguito",
            "location": {"directory": project},
            "agent": "build",
            "permissions": PERMISSIONS,
        }
        data = self.call("post", "/api/session", payload)
        return data["data"]["id"]

    def messages(self, sid):
        data = self.call("get", "/api/session/%s/message" % sid)
        items = data.get("data", data) if isinstance(data, dict) else data
        return items if isinstance(items, list) else []

    def prompt(self, sid, text):
        return self.call("post", "/api/session/%s/prompt" % sid, {"text": text})

    def pending_permissions(self, sid):
        try:
            data = self.call("get", "/api/session/%s/permission" % sid, timeout=20)
        except BridgeError:
            return []
        items = data.get("data", data) if isinstance(data, dict) else data
        if isinstance(items, dict):
            items = [items]
        if not isinstance(items, list):
            log("forma rara de permisos: %s" % json.dumps(data, ensure_ascii=False)[:400])
            return []
        return [x for x in items if isinstance(x, dict) and (x.get("id") or x.get("requestID"))]

    def reply_permission(self, sid, request_id, decision):
        return self.call(
            "post", "/api/session/%s/permission/%s/reply" % (sid, request_id),
            {"decision": decision},
        )


def extract_text(message):
    parts = message.get("content") or []
    out = []
    for p in parts:
        if p.get("type") == "text":
            t = (p.get("text") or "").strip()
            if t:
                out.append(t)
    return "\n".join(out).strip()


def _tool_phrase(part):
    """Traduce una herramienta en una frase corta para el pie de estado."""
    stt = part.get("state") or {}
    name = str(part.get("name") or "")
    inp = stt.get("input") or {}
    archivo = next((str(inp[k]) for k in
                    ("path", "filePath", "file_path", "filename",
                     "target_file", "file") if inp.get(k)), "")
    base = os.path.basename(archivo.replace("\\", "/")) if archivo else ""
    if name in ("read", "see"):
        return "leyendo %s" % (base or "un archivo")
    if name in ("edit", "write", "multiedit", "apply_patch", "patch"):
        return "editando %s" % (base or "un archivo")
    if name in ("grep", "search", "search_files"):
        q = str(inp.get("pattern") or inp.get("query") or "").strip()
        return ("buscando «%s» en tu código" % q[:26]) if q \
            else "buscando en tu código"
    if name in ("glob", "ls", "list"):
        return "listando archivos de la carpeta"
    if name in ("bash", "shell", "run"):
        cmd = str(inp.get("command") or "").strip().replace("\n", " ")
        return "ejecutando «%s»" % cmd[:32] if cmd else "ejecutando un comando"
    if name == "webfetch":
        return "abriendo una web"
    if name in ("task", "agent", "coder"):
        return "delegando en otro agente"
    return ("usando %s" % name) if name else "mirando tu código"


def activity_of(messages):
    """En qué anda el modelo ahora mismo, en una frase para el pie de estado.

    Prioridad: lo que se esta ejecutando ahora > la última acción concreta >
    si ya está escribiendo la respuesta.  Solo mira los mensajes del modelo.
    """
    asistentes = [m for m in messages if m.get("type") == "assistant"]
    if not asistentes:
        return None

    # 1) lo que esta en marcha ahora mismo
    for m in asistentes:
        for p in (m.get("content") or []):
            if p.get("type") == "tool" and \
                    (p.get("state") or {}).get("status") == "running":
                return _tool_phrase(p)

    def hay(m, tipos):
        out = []
        for p in (m.get("content") or []):
            if p.get("type") not in tipos:
                continue
            if p.get("type") in ("text", "reasoning") and \
                    not (p.get("text") or "").strip():
                continue          # texto aún vacío: se está emitiendo
            out.append(p)
        return out

    last = asistentes[-1]
    tools = hay(last, ("tool",))
    # 2) la ultima accion concreta (cada paso trae su herramienta)
    if tools:
        return _tool_phrase(tools[-1])
    # 3) si aun no ha tocado nada, esta pensando o escribiendo
    if hay(last, ("text",)):
        return "redactando la respuesta…"
    if hay(last, ("reasoning",)):
        return "pensando…"

    # 4) respaldos
    for m in reversed(asistentes):
        t = hay(m, ("tool",))
        if t:
            return _tool_phrase(t[-1])
    for m in asistentes:
        if hay(m, ("text",)):
            return "redactando la respuesta…"
    return None


def plain_md(text):
    """Deja el texto del muñeco sin el adorno de markdown.

    El modelo contesta con `**negrita**`, `código` y cercas ```; en una
    burbuja grande se leen como símbolos sueltos, así que se quitan y se
    conserva solo lo legible. Solo se aplica a sus mensajes: los del
    usuario se tal cual (ahí puede haber código y menciones @archivo).
    """
    t = text or ""
    t = re.sub(r"```[^\n]*\n?", "", t)                     # cercas de bloque
    t = re.sub(r"`([^`\n]+)`", r"\1", t)                   # `codigo en linea`
    t = re.sub(r"\*\*\*(?!\s)([^*]+?)(?<!\s)\*\*\*", r"\1", t, flags=re.S)
    t = re.sub(r"\*\*(?!\s)([^*]+?)(?<!\s)\*\*", r"\1", t, flags=re.S)
    t = re.sub(r"(?<!\w)___(?!\s)([^_\n]+?)(?<!\s)___(?!\w)", r"\1", t)
    t = re.sub(r"__(?!\s)([^_]+?)(?<!\s)__", r"\1", t, flags=re.S)
    t = re.sub(r"(?<!\w)\*(?!\s)([^*\n]+?)(?<!\s)\*(?!\w)", r"\1", t)
    t = re.sub(r"(?<!\w)_(?!\s)([^_\n]+?)(?<!\s)_(?!\w)", r"\1", t)
    t = re.sub(r"\[([^\]\n]+)\]\(([^)\s]+)\)", r"\1 (\2)", t)
    t = re.sub(r"(?m)^#{1,6}[ \t]+", "", t)                # ### titulo
    t = re.sub(r"(?m)^[ \t]*-{3,}[ \t]*$", "", t)          # ---- regla
    t = re.sub(r"\n{3,}", "\n\n", t)
    return t.strip()


# ------------------------------------------------------------------ contexto

def active_window_title():
    try:
        user32 = ctypes.windll.user32
        hwnd = user32.GetForegroundWindow()
        if not hwnd:
            return ""
        n = user32.GetWindowTextLengthW(hwnd)
        buf = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(hwnd, buf, n + 1)
        return buf.value
    except Exception:
        return ""


def foreground_pid():
    """PID del proceso de la ventana en primer plano (0 si falla)."""
    try:
        user32 = ctypes.windll.user32
        hwnd = user32.GetForegroundWindow()
        if not hwnd:
            return 0
        pid = ctypes.wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        return pid.value
    except Exception:
        return 0


def guess_file_from_title(title):
    if not title:
        return None
    for seg in re.split(r"\s+[-—|]\s+", title):
        m = FILE_RE.search(seg.strip())
        if m:
            name = m.group(1)
            if name.lower().rsplit(".", 1)[-1] in CODE_EXT:
                return name
    return None


class FileIndex:
    """Indice de nombres de archivo dentro de la carpeta del proyecto."""

    def __init__(self):
        self._by_name = {}
        self._root = None
        self._lock = threading.Lock()
        self._building = False

    def ensure(self, root):
        with self._lock:
            if self._root == root or self._building:
                return
            self._building = True
        threading.Thread(target=self._build, args=(root,), daemon=True).start()

    def _build(self, root):
        found = {}
        count = 0
        try:
            for dirpath, dirnames, filenames in os.walk(root):
                dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS and not d.startswith(".")]
                for fn in filenames:
                    found.setdefault(fn.lower(), []).append(os.path.join(dirpath, fn))
                    count += 1
                    if count > 40000:
                        break
                if count > 40000:
                    break
        except Exception as exc:
            log("index error: %s" % exc)
        with self._lock:
            self._by_name = found
            self._root = root
            self._building = False
        log("indice construido: %d archivos en %s" % (count, root))

    def find(self, name):
        if not name:
            return None
        key = os.path.basename(name).lower()
        with self._lock:
            hits = list(self._by_name.get(key, []))
        if not hits:
            return None
        # preferencia: la que coincida mas con la ruta escrita
        want = name.replace("\\", "/").lower()
        for h in hits:
            if h.replace("\\", "/").lower().endswith(want):
                return h
        return hits[0]


INDEX = FileIndex()


def read_excerpt(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            data = fh.read(MAX_FILE_BYTES + 1)
    except Exception as exc:
        return None, "no se pudo leer: %s" % exc
    truncated = len(data) > MAX_FILE_BYTES
    lines = data.splitlines()
    if len(lines) > MAX_FILE_LINES or truncated:
        head = lines[: MAX_FILE_LINES - 60]
        tail = lines[-60:]
        return (
            "\n".join(head) + "\n\n… (%d lineas omitidas) …\n\n" % (len(lines) - len(head) - len(tail)) +
            "\n".join(tail)
        ), "%s lineas" % len(lines)
    return "\n".join(lines), "%d lineas" % len(lines)


def block(title, body):
    return "── %s ──\n%s" % (title, body)


# --------------------------------------------------------- dibujo vectorial

def _superellipse(cx, cy, rx, ry, scale=1.0, n=3.1, steps=180):
    pts = []
    rx, ry = rx * scale, ry * scale
    for i in range(steps):
        t = 2.0 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        x = rx * math.copysign(abs(c) ** (2.0 / n), c)
        y = ry * math.copysign(abs(s) ** (2.0 / n), s)
        pts.append((cx + x, cy + y))
    return pts


def _vgrad(w, h, top, bottom):
    strip = Image.new("RGB", (1, h))
    px = strip.load()
    for y in range(h):
        f = y / max(1, h - 1)
        px[0, y] = tuple(int(top[i] + (bottom[i] - top[i]) * f) for i in range(3))
    return strip.resize((w, h))


def _blend(a, b, f):
    """Mezcla el color a sobre b con peso f (0..1) y lo deja opaco.

    Evita dibujar figuras con alfa parcial: ImageDraw.Draw(im, "RGBA")
    sustituye los pixeles en vez de fundirlos y deja agujeros.
    """
    return tuple(int(round(a[i] * f + b[i] * (1.0 - f))) for i in range(3)) + (255,)


class Pet:
    """El cuerpo: solo figuras matematicas (elipses, poligonos, arcos)."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.ss = 2
        self.W, self.H = w * self.ss, h * self.ss
        self.cx = self.W * 0.5
        self.cy = self.H * 0.54
        self.rx = self.W * 0.245
        self.ry = self.H * 0.40

        # cuerpo mate grafito; encima, la cara en placa hueso
        self.grad = _vgrad(self.W, self.H, (48, 53, 61), (27, 30, 36))
        self.mask = self._body_mask()
        self.shadow = self._make_shadow()
        self.glow_alive = self._make_glow((63, 191, 156), 0.13)
        self.glow_think = self._make_glow((245, 165, 36), 0.13)
        self.glow_off = self._make_glow((120, 126, 138), 0.05)
        self.vol = self._make_volume()
        self.panel = self._make_panel()
        self.body = self._make_body()
        # bases por estado: lo que no cambia entre frames ya viene montado
        self.bases = {
            "idle": self._compose(self.glow_alive, self.panel),
            "thinking": self._compose(self.glow_think, self.panel),
            "offline": self._compose(self.glow_off, self.panel_off),
        }
        # fondo ya reducido a tamano real: por frame solo se pintan los rasgos
        self.small = {k: v.resize((self.w, self.h), Image.LANCZOS)
                      for k, v in self.bases.items()}
        # recorte que contiene ojos, boca y piloto (coordenadas a escala 2x,
        # en pares, para que coincida exactamente con la reduccion a 1x)
        box = [int(self.cx - self.rx * 0.95), int(self.cy - self.ry * 0.92),
               int(self.cx + self.rx * 1.00), int(self.cy + self.ry * 0.70)]
        self.feat_box = tuple(v - v % 2 for v in box)
        # lienzo de rasgos reutilizado: crear 5 MB en cada frame sale caro
        self._feat = Image.new("RGBA", (self.W, self.H), (0, 0, 0, 0))

    # --- capas estaticas -------------------------------------------------
    def _body_pts(self, scale=1.0):
        return _superellipse(self.cx, self.cy, self.rx, self.ry, scale=scale)

    def _body_mask(self, scale=1.0):
        mask = Image.new("L", (self.W, self.H), 0)
        ImageDraw.Draw(mask).polygon(self._body_pts(scale=scale), fill=255)
        return mask

    def _make_shadow(self):
        im = Image.new("RGBA", (self.W, self.H), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        w = self.rx * 1.0
        h = self.ry * 0.13
        y = self.cy + self.ry * 0.99
        d.ellipse([self.cx - w, y - h, self.cx + w, y + h], fill=(0, 0, 0, 150))
        return im.filter(ImageFilter.GaussianBlur(self.W * 0.022))

    def _edge_fade(self):
        """Cae a cero antes de llegar al borde del lienzo, para que el aura
        no se corte en una linea recta."""
        w, h = self.W, self.H
        m = Image.new("L", (w, h), 0)
        ImageDraw.Draw(m).rectangle([w * 0.03, h * 0.03,
                                     w * 0.97, h * 0.97], fill=255)
        return m.filter(ImageFilter.GaussianBlur(w * 0.03))

    def _make_glow(self, color, power=0.13):
        """Aura tenue tras el cuerpo: separa el grafito del fondo."""
        mask = Image.new("L", (self.W, self.H), 0)
        ImageDraw.Draw(mask).polygon(self._body_pts(scale=1.06), fill=255)
        mask = mask.filter(ImageFilter.GaussianBlur(self.W * 0.030))
        mask = mask.point(lambda v: int(v * power))
        mask = ImageChops.multiply(mask, self._edge_fade())
        layer = Image.new("RGBA", (self.W, self.H), color + (0,))
        layer.putalpha(mask)
        return layer

    def _make_volume(self):
        """Luz arriba y sombra abajo, ya difuminadas: se compone una vez."""
        W, H = self.W, self.H
        cx, cy, rx, ry = self.cx, self.cy, self.rx, self.ry
        layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        d.ellipse([cx - rx * 1.1, cy - ry * 1.30, cx + rx * 1.1, cy + ry * 0.2],
                  fill=(255, 255, 255, 255))
        d.ellipse([cx - rx * 1.1, cy - ry * 0.2, cx + rx * 1.1, cy + ry * 1.5],
                  fill=(0, 0, 0, 255))
        layer.putalpha(layer.getchannel("A").point(lambda v: int(v * 0.14)))
        return layer.filter(ImageFilter.GaussianBlur(W * 0.030))

    def _make_panel(self):
        """La cara: placa hueso con los rasgos oscuros encima."""
        cx, cy, rx, ry = self.cx, self.cy, self.rx, self.ry
        pw, ph = rx * 0.74, ry * 0.52
        py = cy - ry * 0.10
        panel = Image.new("RGBA", (self.W, self.H), (0, 0, 0, 0))
        d = ImageDraw.Draw(panel)
        box = [cx - pw, py - ph, cx + pw, py + ph]
        d.rounded_rectangle(box, radius=int(ph * 0.75), fill=(249, 246, 240, 255))
        d.rounded_rectangle(box, radius=int(ph * 0.75),
                            outline=(196, 188, 175, 255),
                            width=max(1, 2 * self.ss))
        panel.putalpha(Image.composite(panel.getchannel("A"),
                                       Image.new("L", (self.W, self.H), 0),
                                       self.mask))

        # version atenuada, para cuando esta sin conexion
        dark = Image.new("RGBA", (self.W, self.H), (0, 0, 0, 0))
        ImageDraw.Draw(dark).rounded_rectangle(box, radius=int(ph * 0.75),
                                               fill=(0, 0, 0, 255))
        dark.putalpha(ImageChops.multiply(dark.getchannel("A"),
                                          panel.getchannel("A")
                                          ).point(lambda v: int(v * 0.22)))
        self.panel_off = panel.copy()
        self.panel_off.alpha_composite(dark)

        self.panel_cy = py
        return panel

    def _make_body(self):
        """Cuerpo completo (relleno + volumen + contorno), montado una vez."""
        body = Image.new("RGBA", (self.W, self.H), (0, 0, 0, 0))
        body.paste(self.grad, (0, 0), self.mask)
        body.putalpha(self.mask)
        body.alpha_composite(self.vol)
        pts = self._body_pts(scale=1.0)
        ImageDraw.Draw(body).line(pts + [pts[0]], fill=(86, 93, 108, 255),
                                  width=max(2, 3 * self.ss), joint="curve")
        body.putalpha(self.mask)
        return body

    def _compose(self, glow, panel):
        """Aura + sombra + cuerpo + placa en una sola capa (una sola vez)."""
        base = Image.new("RGBA", (self.W, self.H), (0, 0, 0, 0))
        base.alpha_composite(glow)
        base.alpha_composite(self.shadow)
        base.alpha_composite(self.body)
        base.alpha_composite(panel)
        return base

    # --- animación: valores compartidos por render() y signature() --------
    @staticmethod
    def bob_dy(t, thinking):
        """Vaivén de ±1 px del cuerpo."""
        bob = math.sin(t * (1.6 if not thinking else 3.0))
        return 1 if bob > 0.5 else (-1 if bob < -0.5 else 0)

    @staticmethod
    def led_f(t, offline, thinking, talking):
        """Brillo del piloto. Se redondea a pasos de 0,05 (≈4 niveles de
        RGB, imperceptibles): así un segundo de respiración son 4 fotogramas
        en vez de 60, y el bicho se ve igual."""
        if offline or talking:
            v = 1.0
        elif thinking:
            v = 0.60 + 0.40 * abs(math.sin(t * 4.0))
        else:
            v = 0.72 + 0.28 * (0.5 + 0.5 * math.sin(t * 1.8))
        return round(v * 20.0) / 20.0

    @staticmethod
    def mouth_k(t):
        """Apertura de la boca al hablar (también redondeada)."""
        return round(0.35 + 0.65 * abs(math.sin(t * 9.0)), 1)

    def signature(self, state, blink, look, speak, t):
        """Huella visual del fotograma. Si no cambia, el dibujo sale
        idéntico y no merece la pena subirlo a Tk."""
        thinking = state == "thinking"
        talking = speak > 0.0
        return (
            state, blink,
            round(look[0], 2), round(look[1], 2),
            self.bob_dy(t, thinking),
            self.led_f(t, state == "offline", thinking, talking),
            self.mouth_k(t) if talking else 0,
        )

    # --- un frame --------------------------------------------------------
    def render(self, state, blink, look, speak, t):
        """Estado -> imagen RGBA. Todo son figuras: elipses, arcos,
        rectángulos redondeados y una súperelipse para el cuerpo.

        El cuerpo viene ya montado y ya reducido; aquí solo se pintan los
        rasgos, y solo sobre el recorte que los contiene, para no pagar un
        reescalado del lienzo entero 60 veces por segundo."""
        ss = self.ss
        W, H = self.W, self.H

        offline = state == "offline"
        thinking = state == "thinking"
        talking = speak > 0.0
        body_ref = (44, 49, 57)          # color del cuerpo para mezclar alfas

        # --- fondo ya montado y ya reducido (no se recalcula nada) --------
        base = self.small["offline" if offline else
                          ("thinking" if thinking else "idle")]
        dy = self.bob_dy(t, thinking)
        img = Image.new("RGBA", (self.w, self.h), (0, 0, 0, 0))
        img.paste(base, (0, dy))

        # --- rasgos, dibujados a 2x sobre un lienzo que se reutiliza ------
        x0, y0, x1, y1 = self.feat_box
        feat = self._feat
        feat.paste((0, 0, 0, 0), (x0, y0, x1, y1))   # limpia solo esa zona
        d = ImageDraw.Draw(feat)

        py = self.panel_cy
        ew, eh = self.rx * 0.125, self.ry * 0.145
        eye_y = py + self.ry * 0.02
        if blink:
            openness = 0.12
        elif offline:
            openness = 0.10
        elif thinking:
            openness = 0.74
        else:
            openness = 1.0
        lx = max(-1.0, min(1.0, look[0])) * ew * 0.35
        ly = max(-1.0, min(1.0, look[1])) * eh * 0.30
        if thinking:
            lx += ew * 0.24          # mirada de lado, como quien lo piensa
            ly -= eh * 0.20

        for ox in (-self.rx * 0.36, self.rx * 0.36):
            ecx = self.cx + ox
            hh = max(1.6, eh * openness)
            d.rounded_rectangle(
                [ecx - ew + lx, eye_y - hh + ly,
                 ecx + ew + lx, eye_y + hh + ly],
                radius=max(2, int(min(ew, hh) * 0.95)),
                fill=(35, 36, 42, 255),
            )
            if openness > 0.5:
                gr = ew * 0.30
                gx = ecx + lx - ew * 0.42
                gy = eye_y + ly - hh * 0.50
                d.ellipse([gx, gy, gx + gr * 2, gy + gr * 2],
                          fill=(255, 255, 255, 255))

        # --- boca ---------------------------------------------------------
        mx = self.cx
        my = py + self.ry * 0.26
        mw = self.rx * 0.17
        if offline or thinking:
            d.line([mx - mw * 0.65, my, mx + mw * 0.65, my],
                   fill=_blend((74, 70, 74), (249, 246, 240), 0.75),
                   width=max(2, 3 * ss))
        elif talking:
            k = self.mouth_k(t)
            hh = self.ry * 0.15 * k
            d.rounded_rectangle([mx - mw * 0.5, my - hh,
                                 mx + mw * 0.5, my + hh],
                                radius=max(2, int(min(mw * 0.5, hh) * 0.95)),
                                fill=(46, 44, 50, 255))
        else:
            box = [mx - mw, my - self.ry * 0.15, mx + mw, my + self.ry * 0.15]
            d.arc(box, start=18, end=162, fill=(74, 70, 74, 255),
                  width=max(2, 3 * ss))

        # --- piloto de estado --------------------------------------------
        r = W * 0.016
        px_, py_ = self.cx + self.rx * 0.74, self.cy - self.ry * 0.70
        if offline:
            col = (98, 104, 116)
            d.ellipse([px_ - r * 1.9, py_ - r * 1.9,
                       px_ + r * 1.9, py_ + r * 1.9],
                      outline=(146, 152, 164, 255), width=max(2, 2 * ss))
        elif thinking:
            col = (245, 165, 36)
        else:
            col = (63, 191, 156)
        f = self.led_f(t, offline, thinking, talking)
        d.ellipse([px_ - r, py_ - r, px_ + r, py_ + r],
                  fill=_blend(col, body_ref, f))

        # se reduce solo la zona de los rasgos y se pega sobre el fondo.
        # BOX = promedio exacto de los 2x2 (el 2x es la muestra que sobra)
        trozo = feat.crop((x0, y0, x1, y1)).resize(
            ((x1 - x0) // ss, (y1 - y0) // ss), Image.BOX)
        img.alpha_composite(trozo, dest=(x0 // ss, y0 // ss + dy))
        return img


def WATCH():
    return (245, 178, 66, 255)


# --------------------------------------------------------------------- app

class App:
    def __init__(self, root):
        self.root = root
        self.q = queue.Queue()
        self.bridge = Bridge()
        self.session_id = STATE.get("session_id")
        self.project = STATE.get("project") or os.path.dirname(
            os.path.dirname(os.path.abspath(__file__))
        )
        self.history = list(STATE.get("history") or [])
        self.auto_attach = bool(STATE.get("auto_attach", True))
        self.attach_clip = False
        self.state = "idle"
        self.busy = False
        self.close_on_end = False
        self.look = [0.0, 0.0]
        self.blink_until = 0.0
        self.next_blink = time.time() + random.uniform(2.0, 5.0)
        self.speak_until = 0.0
        self._next_frame = time.time()
        self._budget = float(FRAME_MS)
        self._f_count, self._f_sum = 0, 0.0
        self._sig = None                     # huella del último frame pintado
        self.perm_event = threading.Event()
        self.perm_decision = None
        self.status_text = "conectando…"
        self.active_file = None
        # hasta cuándo se mantiene el ultimo aviso en el pie de estado
        # (para que "viendo: archivo.py" no lo pise en 2 s)
        self.status_hold = 0.0
        self._indexing = None             # None = todavia no lo ha mirado

        INDEX.ensure(self.project)

        self._build_ui()
        self._restore_geometry()
        self._restore_history()
        self._hotkey_start()

        self.root.after(1, self._animate)
        self.root.after(150, self._pump)
        self.root.after(1200, self._poll_window)
        self.root.after(400, self._connect)
        self.root.after(500, self._poll_index)

        self.root.protocol("WM_DELETE_WINDOW", self.quit)

    # ------------------------------------------------------------ interfaz
    def _build_ui(self):
        r = self.root
        r.title("amiguito")
        r.configure(bg=LINE)
        r.overrideredirect(True)
        r.wm_attributes("-topmost", True)

        pad = tk.Frame(r, bg=LINE)
        pad.pack(fill="both", expand=True)
        self.panel = tk.Frame(pad, bg=PANEL)
        self.panel.pack(padx=S(1), pady=S(1), fill="both", expand=True)

        # cabecera
        head = tk.Frame(self.panel, bg=PANEL)
        head.pack(fill="x", padx=S(12), pady=(S(11), S(4)))
        d = S(10)
        self.dot = tk.Canvas(head, width=d, height=d, bg=PANEL, highlightthickness=0)
        self.dot_oval = self.dot.create_oval(1, 1, d - 1, d - 1, fill=ACCENT, outline="")
        self.dot.pack(side="left", pady=(S(3), 0))
        tk.Label(head, text="amiguito", bg=PANEL, fg=TEXT, font=(FONT, 16, "bold")).pack(
            side="left", padx=(S(8), 0)
        )
        self.btn_min = self._icon(head, "—", self.hide_to_pill)
        self.btn_close = self._icon(head, "×", self.quit)
        self.btn_close.pack(side="right", padx=(S(6), 0))
        self.btn_min.pack(side="right")

        # linea de estado
        self.status = tk.Label(
            self.panel, text=self.status_text, bg=PANEL, fg=DIM,
            font=(FONT, 13), anchor="w", padx=0,
        )
        self.status.pack(fill="x", padx=S(14))

        # zona del bicho
        self.pet_canvas = tk.Canvas(
            self.panel, width=WIDTH - S(4), height=PET_H, bg=PANEL,
            highlightthickness=0, bd=0,
        )
        self.pet_canvas.pack(pady=(S(2), 0))
        self.pet = Pet(WIDTH - S(4), PET_H)
        self.pet_item = self.pet_canvas.create_image(0, 0, anchor="nw")
        self.pet_img = None

        # conversacion
        self.chat = tk.Canvas(
            self.panel, width=WIDTH - S(4), height=CHAT_H, bg=PANEL,
            highlightthickness=0, bd=0,
        )
        self.chat.pack(fill="x")
        self.chat_inner = tk.Frame(self.chat, bg=PANEL)
        self.chat.create_window((0, 0), window=self.chat_inner, anchor="nw",
                                width=WIDTH - S(12))
        self.chat_inner.bind(
            "<Configure>",
            lambda e: self.chat.configure(scrollregion=self.chat.bbox("all")),
        )
        for w in (self.chat, self.chat_inner):
            w.bind("<MouseWheel>", self._wheel)
            w.bind("<Enter>", lambda e: self.chat.bind_all("<MouseWheel>", self._wheel))
            w.bind("<Leave>", lambda e: self.chat.unbind_all("<MouseWheel>"))

        # escribiendo…
        self.typing = tk.Label(
            self.panel, text="", bg=PANEL, fg=ACCENT, font=(FONT, 13, "italic"), anchor="w"
        )

        # composer
        comp = tk.Frame(self.panel, bg=PANEL)
        comp.pack(fill="x", padx=S(12), pady=(S(8), S(4)))
        self.entry = tk.Entry(
            comp, bg=BUB_USER, fg=TEXT, insertbackground=TEXT, relief="flat",
            font=(FONT, 14), bd=0, highlightthickness=1, highlightcolor=ACCENT,
            highlightbackground=LINE,
        )
        self.entry.pack(side="left", fill="x", expand=True, ipady=S(10), padx=(0, S(8)))
        self.entry.bind("<Return>", lambda e: self.send())

        send = tk.Button(
            comp, text="enviar", command=self.send, relief="flat", bd=0,
            bg=ACCENT, fg="#07231f", activebackground="#7ff3da",
            font=(FONT, 14, "bold"), padx=S(14), pady=S(7), cursor="hand2",
        )
        send.pack(side="right")

        # chips
        chips = tk.Frame(self.panel, bg=PANEL)
        chips.pack(fill="x", padx=S(12), pady=(0, S(12)))
        self.chip_file = self._chip(chips, "archivo", self.toggle_auto)
        self.chip_clip = self._chip(chips, "selección", self.attach_selection)
        self._chip(chips, "carpeta", self.choose_project)
        self._chip(chips, "nueva charla", self.new_chat)
        self._paint_chips()

        # arrastrar por cabecera y bicho
        for widget in (head, self.pet_canvas, self.status):
            widget.bind("<ButtonPress-1>", self._drag_start)
            widget.bind("<B1-Motion>", self._drag_move)
        for child in head.winfo_children():
            child.bind("<ButtonPress-1>", self._drag_start)
            child.bind("<B1-Motion>", self._drag_move)

        self.entry.focus_set()

    def _icon(self, parent, text, command):
        b = tk.Button(
            parent, text=text, command=command, relief="flat", bd=0, bg=PANEL,
            fg=DIM, activebackground=BUB_USER, activeforeground=TEXT,
            font=(FONT, 14), width=2, cursor="hand2",
        )
        b.pack(side="right")
        return b

    def _chip(self, parent, text, command):
        b = tk.Button(
            parent, text=text, command=command, relief="flat", bd=0,
            bg=BUB_PET, fg=DIM, activebackground=BUB_USER, activeforeground=TEXT,
            font=(FONT, 12), padx=S(10), pady=S(5), cursor="hand2",
        )
        b.pack(side="left", padx=(0, S(6)))
        return b

    def _paint_chips(self):
        self.chip_file.configure(
            fg="#07231f" if self.auto_attach else DIM,
            bg=ACCENT if self.auto_attach else BUB_PET,
        )
        self.chip_clip.configure(
            fg="#2a1c05" if self.attach_clip else DIM,
            bg=WARN if self.attach_clip else BUB_PET,
        )

    # ------------------------------------------------------------ geometria
    def _restore_geometry(self):
        # solo la posición: el tamaño lo marca el contenido, así la ventana
        # crece sola si se amplían las fuentes (antes se restauraba el
        # tamaño viejo y el texto seguía apretado)
        geo = STATE.get("geometry")
        m = re.search(r"\+(\d+)\+(\d+)", geo) if isinstance(geo, str) else None
        if m:
            self.root.geometry("+%d+%d" % (int(m.group(1)), int(m.group(2))))
        else:
            self.root.geometry("+%d+%d" % (S(140), S(120)))

    def _save_geometry(self):
        try:
            STATE["geometry"] = self.root.geometry()
        except Exception:
            pass

    def _drag_start(self, event):
        self._dx = event.x_root - self.root.winfo_x()
        self._dy = event.y_root - self.root.winfo_y()

    def _drag_move(self, event):
        x = event.x_root - self._dx
        y = event.y_root - self._dy
        self.root.geometry("+%d+%d" % (x, y))

    # ------------------------------------------------------------ historial
    def _restore_history(self):
        for who, text in self.history[-40:]:
            self._add_bubble(who, text, animate=False)
        self._scroll_bottom()

    def _add_bubble(self, who, text, animate=True):
        user = who == "user"
        if not user:
            text = plain_md(text)          # sus mensajes, sin `**` ni acentos
        wrap = tk.Frame(self.chat_inner, bg=PANEL)
        lbl = tk.Label(
            wrap, text=text, justify="left" if not user else "right",
            wraplength=WRAP, bg=BUB_USER if user else BUB_PET,
            fg=TEXT if not user else "#cfe3ff", font=(FONT, 14),
            padx=S(13), pady=S(10), relief="flat", bd=0,
        )
        lbl.pack(anchor="e" if user else "w")
        wrap.pack(anchor="e" if user else "w", fill="x", padx=S(4), pady=S(3))
        if animate:
            self._scroll_bottom()
        return wrap

    def _add_system(self, text):
        wrap = tk.Frame(self.chat_inner, bg=PANEL)
        tk.Label(
            wrap, text=text, justify="left", wraplength=WRAP_SYS, bg=PANEL,
            fg=DIM, font=(FONT, 12, "italic"), padx=S(4), pady=S(3),
        ).pack(anchor="w")
        wrap.pack(anchor="w", fill="x", padx=S(6), pady=S(2))
        self._scroll_bottom()

    def _scroll_bottom(self):
        self.root.update_idletasks()
        self.chat.yview_moveto(1.0)

    def _wheel(self, event):
        delta = int(event.delta / 120) if event.delta else 0
        if delta:
            self.chat.yview_scroll(-delta, "units")

    # ------------------------------------------------------------- estado
    def set_status(self, text, color=DIM):
        self.status_text = text
        self.status.configure(text=text, fg=color)

    def set_state(self, state):
        self.state = state
        if state == "thinking":
            self.dot.itemconfigure(self.dot_oval, fill=WARN)
        elif state == "offline":
            self.dot.itemconfigure(self.dot_oval, fill=DANGER)
        else:
            self.dot.itemconfigure(self.dot_oval, fill=ACCENT)

    # ---------------------------------------------------------- conexion
    def _connect(self):
        threading.Thread(target=self._connect_worker, daemon=True).start()

    def _connect_worker(self):
        try:
            self.q.put(("status", "conectando con OpenCode…"))
            info = self.bridge.info()
            self.q.put(("notice", "conectado · opencode %s" % info.get("version", "")))
            if not self.session_id:
                self.session_id = self.bridge.create_session(self.project)
                STATE["session_id"] = self.session_id
                save_state(STATE)
                self.q.put(("notice", "conectado · sesión nueva"))
                self.q.put(("persona", None))
        except Exception as exc:
            log("connect error: %s" % exc)
            self.q.put(("offline", str(exc)))

    def _poll_index(self):
        """Avisa de cuando esta indexando tu carpeta y de cuando termina."""
        try:
            building = bool(INDEX._building)
            if building != self._indexing:
                self._indexing = building
                if building:
                    self.set_status("indexando tu carpeta…", DIM)
                else:
                    total = sum(len(v) for v in INDEX._by_name.values())
                    self.set_status("listo · %d archivos en la carpeta" % total, ACCENT)
                    self.status_hold = time.time() + 5
        except Exception:
            pass
        self.root.after(800, self._poll_index)

    # ------------------------------------------------------------ envio
    def send(self):
        text = self.entry.get().strip()
        if not text or self.busy:
            return
        if self.attach_clip:
            self.attach_clip = False
            self._paint_chips()
        self.entry.delete(0, "end")
        self._push_user(text)

    def _push_user(self, text):
        self._add_bubble("user", text)
        self.history.append(["user", text])
        self.history = self.history[-80:]
        self._save_state()
        self.busy = True
        self.set_state("thinking")
        self.typing.configure(text="escribiendo…")
        self.typing.pack(fill="x", padx=14, pady=(0, 2))
        self._scroll_bottom()
        threading.Thread(target=self._worker, args=(text,), daemon=True).start()

    def _compose(self, text):
        chunks = [text]
        extras = []
        adjuntos = []

        # menciones @archivo
        for token in re.findall(r"@([\w.\-/\\]+)", text):
            path = INDEX.find(token)
            if path:
                body, info = read_excerpt(path)
                if body:
                    extras.append(block("%s · %s" % (path, info), body))
                    adjuntos.append((os.path.basename(path), info))

        # archivo activo
        if self.auto_attach and self.active_file:
            if not any(self.active_file in e for e in extras):
                path = INDEX.find(self.active_file)
                if path:
                    body, info = read_excerpt(path)
                    if body:
                        extras.append(block("archivo activo: %s · %s" % (path, info), body))
                        adjuntos.append((os.path.basename(path), info))

        # seleccion copiada
        if self.attach_clip:
            try:
                clip = self.root.clipboard_get()
                if clip and clip.strip():
                    clip = clip[:MAX_FILE_BYTES]
                    extras.append(block("texto/código que he copiado", clip))
                    adjuntos.append(("portapapeles", "%d caracteres" % len(clip)))
            except Exception:
                pass

        if extras:
            chunks.append("\n".join(extras))
        return "\n\n".join(chunks), adjuntos

    def _worker(self, text):
        t0 = time.time()
        try:
            if not self.bridge.exe:
                raise BridgeError("No encuentro el CLI de OpenCode.")
            sid = self.session_id or self.bridge.create_session(self.project)
            self.session_id = sid
            STATE["session_id"] = sid
            self._save_state()

            INDEX.ensure(self.project)
            time.sleep(0.4)

            before = {m.get("id") for m in self.bridge.messages(sid)}
            payload, adjuntos = self._compose(text)
            if adjuntos:
                self.q.put(("note", "adjuntado: %s" % "; ".join(
                    ("%s · %s" % a) if a[1] else a[0] for a in adjuntos)))
                self.q.put(("status", "adjuntando %s"
                                   % ", ".join(a[0] for a in adjuntos[:2])))
                time.sleep(0.45)      # deja que el aviso se lea en el pie
            self.q.put(("status", "hablando con OpenCode…"))
            self.bridge.prompt(sid, payload)
            self.q.put(("status", "esperando la respuesta…"))
            aviso = "esperando la respuesta…"

            deadline = time.time() + 240
            while time.time() < deadline:
                time.sleep(1.2)
                pending = self.bridge.pending_permissions(sid)
                if pending:
                    req = pending[0]
                    rid = req.get("id") or req.get("requestID")
                    self.perm_decision = None
                    self.perm_event.clear()
                    self.q.put(("status", "esperando tu permiso…"))
                    self.q.put(("permission", req))
                    self.perm_event.wait(timeout=180)
                    decision = self.perm_decision or "reject"
                    self.perm_event.clear()
                    try:
                        self.bridge.reply_permission(sid, rid, decision)
                    except Exception as exc:
                        log("reply permission: %s" % exc)
                    self.q.put(("status", "esperando la respuesta…"))
                    aviso = "esperando la respuesta…"
                    continue

                new = [
                    m for m in self.bridge.messages(sid)
                    if m.get("id") not in before
                ]
                new.sort(key=lambda m: (m.get("time") or {}).get("created") or 0)

                # de vez en cuando se cuenta que esta haciendo
                act = activity_of(new)
                if act and act != aviso:
                    aviso = act
                    self.q.put(("status", act))

                # el "idle" final marca que la ejecucion ha terminado
                run_end = next(
                    (m for m in reversed(new) if m.get("type") == "idle"), None
                )
                if run_end is None:
                    continue

                err = next(
                    (m for m in reversed(new)
                     if m.get("type") == "assistant" and m.get("finish") == "error"),
                    None,
                )
                if err is not None:
                    e = err.get("error") or {}
                    msg = e.get("message") or "el modelo ha fallado"
                    if e.get("type") == "provider.auth":
                        msg = ("el tier gratuito de OpenCode no deja usar el modelo "
                               "desde aquí. Abre OpenCode Desktop y reintenta.")
                    self.q.put(("sys", "no he podido responder: %s" % msg))
                    return

                if run_end.get("outcome") not in (None, "succeeded"):
                    self.q.put(("sys", "la ejecución terminó con «%s»."
                                        % run_end.get("outcome")))
                    return

                texts = [
                    t for t in (extract_text(m) for m in new
                                if m.get("type") == "assistant") if t
                ]
                if texts:
                    self.q.put(("notice", "respondido en %d s"
                                        % max(1, int(time.time() - t0))))
                    self.q.put(("reply", texts[-1]))
                else:
                    self.q.put(("sys", "terminé de mirar, pero sin texto que contarte."))
                return
            self.q.put(("sys", "se me ha quedado colgada la respuesta (timeout)."))
        except Exception as exc:
            log("worker error:\n" + traceback.format_exc())
            self.q.put(("error", str(exc)))

    # -------------------------------------------------------- principal
    def _pump(self):
        try:
            while True:
                kind, payload = self.q.get_nowait()
                if kind == "status":
                    self.set_status(payload, ACCENT)
                elif kind == "notice":
                    # aviso que se queda unos segundos en el pie
                    self.set_status(payload, ACCENT)
                    self.status_hold = time.time() + 5
                elif kind == "note":
                    # linea de contexto en la conversacion (no cierra el turno)
                    self._add_system(payload)
                elif kind == "offline":
                    self.set_state("offline")
                    self.set_status("sin conexión · abre OpenCode Desktop", DANGER)
                    self._add_system("no llego a OpenCode: %s" % payload)
                    self._end_turn()
                elif kind == "persona":
                    self._push_user(PERSONA.format(project=self.project))
                    continue
                elif kind == "reply":
                    self.speak_until = time.time() + min(4.0, 1.2 + len(payload) / 240.0)
                    self._add_bubble("pet", payload)
                    self.history.append(["pet", payload])
                    self.history = self.history[-80:]
                    self._save_state()
                    self._end_turn()
                elif kind == "sys":
                    self._add_system(payload)
                    self._end_turn()
                elif kind == "error":
                    self._add_system("algo ha fallado: %s" % payload)
                    self._end_turn()
                elif kind == "permission":
                    self._ask_permission(payload)
                elif kind == "toggle":
                    self.toggle_visibility()
        except queue.Empty:
            pass
        self.root.after(150, self._pump)

    def _end_turn(self):
        self.busy = False
        self.typing.configure(text="")
        self.typing.pack_forget()
        if self.state != "offline":
            self.set_state("idle")
        self._scroll_bottom()

    def _ask_permission(self, req):
        action = str(req.get("action") or "")
        resource = str(req.get("resource") or req.get("pattern") or "")
        labels = {
            "edit": "Quiere modificar un archivo",
            "shell": "Quiere ejecutar un comando",
            "webfetch": "Quiere abrir una URL",
            "external_directory": "Quiere leer fuera de la carpeta",
            "read": "Quiere leer un archivo",
        }
        title = labels.get(action, "Pide permiso para una acción")
        if action == "edit":
            detail = "Se trata de escribir en:\n%s" % resource
        elif action == "shell":
            detail = "Comando:\n%s" % resource
        else:
            detail = resource or action

        dlg = tk.Toplevel(self.root)
        dlg.title("Permiso")
        dlg.configure(bg=BG)
        dlg.transient(self.root)
        dlg.wm_attributes("-topmost", True)
        dlg.resizable(False, False)

        box = tk.Frame(dlg, bg=PANEL, padx=S(16), pady=S(14))
        box.pack(fill="both", expand=True)
        tk.Label(box, text="amiguito", bg=PANEL, fg=WARN, font=(FONT, 12)).pack(anchor="w")
        tk.Label(box, text=title, bg=PANEL, fg=TEXT, font=(FONT, 16, "bold"),
                 wraplength=WRAP_DLG, justify="left").pack(anchor="w", pady=(S(2), S(8)))
        tk.Label(box, text=detail, bg=PANEL, fg=DIM, font=(FONT, 12),
                 wraplength=WRAP_DLG, justify="left").pack(anchor="w", pady=(0, S(12)))

        row = tk.Frame(box, bg=PANEL)
        row.pack(anchor="e")

        def decide(value):
            self.perm_decision = value
            self.perm_event.set()
            dlg.destroy()

        def on_close():
            decide("reject")

        tk.Button(row, text="no permitir", command=lambda: decide("reject"),
                  relief="flat", bd=0, bg=BUB_PET, fg=DIM, activebackground=BUB_USER,
                  font=(FONT, 12), padx=S(12), pady=S(7),
                  cursor="hand2").pack(side="left", padx=(0, S(8)))
        tk.Button(row, text="permitir una vez", command=lambda: decide("once"),
                  relief="flat", bd=0, bg=ACCENT, fg="#07231f", activebackground="#7ff3da",
                  font=(FONT, 12, "bold"), padx=S(12), pady=S(7),
                  cursor="hand2").pack(side="left")

        dlg.protocol("WM_DELETE_WINDOW", on_close)
        dlg.geometry("+%d+%d" % (
            self.root.winfo_rootx() + S(40), self.root.winfo_rooty() + S(120)
        ))
        self.root.wait_window(dlg)
        if not self.perm_event.is_set():
            self.perm_decision = "reject"
            self.perm_event.set()

    # ------------------------------------------------------------ acciones
    def toggle_auto(self):
        self.auto_attach = not self.auto_attach
        self._paint_chips()
        self._save_state()
        self._add_system(
            "adjuntaré el archivo en el que estés" if self.auto_attach
            else "ya no adjunto el archivo activo"
        )

    def attach_selection(self):
        self.attach_clip = True
        self._paint_chips()
        self._add_system("pegaré lo que tengas copiado en el próximo mensaje")

    def choose_project(self):
        from tkinter import filedialog
        path = filedialog.askdirectory(initialdir=self.project, title="Carpeta del proyecto")
        if path and path != self.project:
            self.project = path
            STATE["project"] = path
            STATE["session_id"] = None
            self.session_id = None
            self._save_state()
            INDEX.__init__()
            INDEX.ensure(self.project)
            self.history = []
            STATE["history"] = []
            for child in self.chat_inner.winfo_children():
                child.destroy()
            self._add_system("carpeta nueva: %s" % path)
            self.set_status("reconectando…", DIM)
            self._connect()

    def new_chat(self):
        if self.busy:
            return
        self.session_id = None
        STATE["session_id"] = None
        self.history = []
        STATE["history"] = []
        self._save_state()
        for child in self.chat_inner.winfo_children():
            child.destroy()
        self.set_status("empezando charla nueva…", DIM)
        threading.Thread(target=self._connect_worker, daemon=True).start()

    def hide_to_pill(self):
        self._last_geo = self.root.geometry()
        self.root.withdraw()
        pill = tk.Toplevel(self.root)
        pill.title("")
        pill.overrideredirect(True)
        pill.wm_attributes("-topmost", True)
        pill.configure(bg=LINE)
        body = tk.Frame(pill, bg=PANEL, padx=2, pady=2)
        body.pack()
        tk.Label(body, text="  ◉  amiguito", bg=PANEL, fg=ACCENT, font=(FONT, 12, "bold"),
                 cursor="hand2").pack()
        x, y = self.root.winfo_x(), self.root.winfo_y()
        pill.geometry("+%d+%d" % (max(8, x), max(8, y)))

        dx = dy = 0

        def start(e):
            nonlocal dx, dy
            dx, dy = e.x_root - pill.winfo_x(), e.y_root - pill.winfo_y()

        def move(e):
            pill.geometry("+%d+%d" % (e.x_root - dx, e.y_root - dy))

        def restore(e=None):
            geo = pill.geometry().split("+", 1)
            self.root.geometry("+%s" % geo[1] if len(geo) > 1 else self._last_geo)
            self.root.deiconify()
            pill.destroy()

        for w in (pill, body):
            w.bind("<ButtonPress-1>", start)
            w.bind("<B1-Motion>", move)
            w.bind("<ButtonRelease-1>", restore)
        body.winfo_children()[0].bind("<ButtonPress-1>", start)
        body.winfo_children()[0].bind("<B1-Motion>", move)
        body.winfo_children()[0].bind("<ButtonRelease-1>", restore)
        self._pill = pill

    def toggle_visibility(self):
        if self.root.state() == "withdrawn":
            self.root.deiconify()
        else:
            self.hide_to_pill()

    def quit(self):
        self._save_geometry()
        self._save_state()
        try:
            self._hotkey_stop()
        except Exception:
            pass
        self.root.destroy()

    def _save_state(self):
        STATE.update({
            "session_id": self.session_id,
            "project": self.project,
            "auto_attach": self.auto_attach,
            "history": self.history[-80:],
        })
        self._save_geometry()
        save_state(STATE)

    # ---------------------------------------------------------- ventana activa
    def _poll_window(self):
        # si el primer plano somos nosotros (escribiendo en el muñeco,
        # arrastrándolo, picando un chip…) no se pierde el contexto: se
        # mantiene la última ventana ajena que se estaba mirando —p. ej.
        # Visual Studio Code— y se vuelve a mirar enseguida por si el
        # usuario ya ha vuelto a su editor
        if foreground_pid() == os.getpid():
            self.root.after(700, self._poll_window)
            return

        title = active_window_title()
        if not title:                      # transición o ventana sin título
            self.root.after(1000, self._poll_window)
            return

        name = guess_file_from_title(title)
        self.active_file = name
        if self.state == "offline":
            pass
        elif self.busy:
            pass
        elif time.time() < self.status_hold:
            pass                      # deja el ultimo aviso unos segundos
        elif name:
            self.set_status("viendo: %s" % name, ACCENT)
        else:
            short = title if len(title) < 60 else title[:57] + "…"
            self.set_status(short, DIM)
        self.root.after(2000, self._poll_window)

    # ------------------------------------------------------------- animacion
    def _animate(self):
        # con la ventana oculta (minimizado a la pastilla) no se dibuja nada:
        # a 60 fps eso ahorra ~la mitad de un nucleo. Se comprueba cada
        # 200 ms y, al restaurar, se reanuda en el propio frame.
        if self.root.state() == "withdrawn":
            self._next_frame = time.time()
            self.root.after(200, self._animate)
            return

        now = time.time()
        if now >= self.next_blink and self.state == "idle":
            self.blink_until = now + 0.13
            self.next_blink = now + random.uniform(2.4, 5.6)
        blink = now < self.blink_until

        px = self.pet_canvas.winfo_rootx() + (WIDTH - S(4)) / 2
        py = self.pet_canvas.winfo_rooty() + PET_H * 0.55
        try:
            wx, wy = self.root.winfo_pointerxy()
            self.look[0] += ((wx - px) / (220.0 * SCALE) - self.look[0]) * 0.25
            self.look[1] += ((wy - py) / (180.0 * SCALE) - self.look[1]) * 0.25
        except Exception:
            pass

        speak = 1.0 if now < self.speak_until else 0.0

        # si el fotograma sale igual que el anterior no se vuelve a dibujar
        # ni a subir a Tk: el bicho sigue ahí, idéntico, y nos ahorramos
        # el render y las 6 ms de PhotoImage
        sig = self.pet.signature(self.state, blink, self.look, speak, now)
        if sig != self._sig:
            self._sig = sig
            img = self.pet.render(self.state, blink, self.look, speak, now)
            self.pet_img = ImageTk.PhotoImage(img)
            self.pet_canvas.itemconfigure(self.pet_item, image=self.pet_img)

        # ritmo fijo: descuenta lo que ya ha tardado el propio frame.
        # antes se reprogramaba a "75 ms + trabajo" y caia a ~10 fps.
        work_ms = (time.time() - now) * 1000.0

        # el ritmo se ajusta a lo que ha costado el frame, con un 35 % de
        # holgura: si un frame pica se relaja (sin forzar el hilo de la
        # interfaz) y al siguiente vuelve a 60 fps sin quedarse atascado
        self._budget = max(float(FRAME_MS), min(66.0, work_ms * 1.35))

        self._next_frame += self._budget / 1000.0
        real = time.time()
        if real - self._next_frame > 0.10:      # atraso grande: realinear
            self._next_frame = real
        delay = max(0, (self._next_frame - real) * 1000)
        self.root.after(max(1, int(delay)), self._animate)

        # diagnostico: se anota una sola vez, a los ~250 frames
        if self._f_count is not None:
            self._f_count += 1
            self._f_sum += work_ms
            if self._f_count >= 250:
                work = self._f_sum / self._f_count
                log("anim: %.1f ms de trabajo por frame (ritmo %.0f ms -> %.0f fps)"
                    % (work, self._budget, 1000.0 / max(self._budget, work)))
                self._f_count = None

    # ------------------------------------------------------------- hotkey
    def _hotkey_start(self):
        self._hk_thread_id = None

        def runner():
            try:
                user32 = ctypes.windll.user32
                VK_A, MOD = 0x41, 0x0001 | 0x0002  # ctrl+shift+A
                if not user32.RegisterHotKey(None, 0xA11, MOD, VK_A):
                    log("no pude registrar ctrl+shift+a")
                    return
                self._hk_thread_id = ctypes.windll.kernel32.GetCurrentThreadId()
                msg = ctypes.wintypes.MSG()
                while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                    if msg.message == 0x0312:
                        self.q.put(("toggle", None))
                    user32.TranslateMessage(ctypes.byref(msg))
                    user32.DispatchMessageW(ctypes.byref(msg))
                user32.UnregisterHotKey(None, 0xA11)
            except Exception as exc:
                log("hotkey error: %s" % exc)

        threading.Thread(target=runner, daemon=True).start()

    def _hotkey_stop(self):
        if self._hk_thread_id:
            ctypes.windll.kernel32.PostThreadMessageW(self._hk_thread_id, 0x0012, 0, 0)


# --------------------------------------------------------------------- main

def main():
    log("arranque  argv=%s" % sys.argv)

    def hook(exc_type, exc, tb):
        log("excepcion:\n" + "".join(traceback.format_exception(exc_type, exc, tb)))
        try:
            messagebox.showerror("amiguito", "Algo ha fallado. Mira el log:\n%s" % LOG_PATH)
        except Exception:
            pass

    sys.excepthook = hook

    # resolucion de 1 ms: sin esto Windows programa cada `after` con paso de
    # 15,6 ms y la animacion se nota a saltos
    try:
        ctypes.windll.winmm.timeBeginPeriod(1)
    except Exception:
        pass

    root = tk.Tk()
    # Ojo: aquí se fijaba "tk scaling" a 1.0 y arruinaba la tipografía.
    # Tk mide las fuentes en puntos y las convierte con ese valor: en tu
    # pantalla (144 dpi) el correcto es 1,998 y con 1.0 un 14 pt salía
    # 19 px en vez de 38, es decir, la mitad de grande. Sin tocarlo,
    # la letra sale del tamaño justo y nítida.
    App(root)
    root.mainloop()
    log("salida limpia")
    try:
        ctypes.windll.winmm.timeEndPeriod(1)
    except Exception:
        pass


if __name__ == "__main__":
    main()
