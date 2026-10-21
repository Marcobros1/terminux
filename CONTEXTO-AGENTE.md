# amiguito — contexto para análisis por un agente externo

Documento de traspaso. Si vas a analizar (o modificar) la app, lee esto antes de tocar nada:
aquí está lo que el código **no** cuenta por sí solo: contratos con programas ajenos, decisiones
ya tomadas, defectos conocidos y comprobaciones que ya pasan.

> **Carpeta del proyecto:** `C:\Users\Marco\Documents\Default Project\mi-amiguito\`
> **Fichero único:** `amiguito.py` (1 679 líneas, ~65 KB). Todo el resto es documentación
> o el lanzador. Los números de línea de este documento **se desplazan** al editar: navega
> por los encabezados de sección (`# ---- persistencia`, `# ---- app`, …), no por la línea.

> **Reconstrucción en Rust (2026-10-21):** la app tkinter de este documento es la **base de
> conocimiento y contrato de referencia**; la nueva app se escribe en `Cargo.toml` + `src\`
> (`main.rs` · `app.rs` · `ui.rs`) y su plan que manda es `PLAN-RECONSTRUCCION.md`.
> **Estado: hito M0 completado y verificado** — overlay Win32 sin bordes, siempre encima,
> translúcido (alfa por píxel vía `UpdateLayeredWindow`; `softbuffer` descartado por no soportar
> alfa), arrastrable, DPI 150 % nítido, bucle ≤30 fps con pausa si está oculta.
> **Medidas release: 0,20 % CPU · 24,6 MB RAM · binario 0,80 MB** (app vieja: 110,4 MB ·
> 2,27 s CPU / 6 s). Pendiente: commit (orden del dueño) y M1.

---

## 1. Qué es

Un **widget flotante de escritorio** (Windows, tkinter) que hace de compañero mientras el
usuario programa: ve su código real, conversa con los modelos de OpenCode y avisa de lo que
hace. No es una web, no hay backend propio, no hay imágenes: el cuerpo del muñeco está
dibujado con figuras vectoriales (Pillow) a cada fotograma.

```
mi-amiguito/
├── amiguito.py        ← la aplicación entera
├── iniciar.bat        ← doble clic: la arranca con pythonw (si no, python)
├── README.md          ← manual de uso
├── CONTEXTO-AGENTE.md ← este documento
└── index.html         ← PROTOTIPO WEB DESCARTADO, se puede borrar
```

Lanzamiento: `iniciar.bat` (usa `pythonw` si existe) o `python amiguito.py` para ver consola.

---

## 2. Entorno (todo comprobado en esta máquina)

| Dato | Valor |
|---|---|
| Python / tkinter / Pillow | 3.9.13 · 8.6 · 11.3.0 |
| Sistema | Windows 10/11, consola **cp1252** (por eso `sys.stdout.reconfigure(...)` al inicio de los scripts de prueba) |
| Pantalla | **2560×1440 al 150 %** → 144 dpi → `SCALE = 1.5`, `S(v)` convierte píxeles lógicos a reales |
| CLI de OpenCode | **solo existe como `%APPDATA%\npm\opencode.cmd`** → todas las llamadas pasan por `["cmd.exe", "/c", exe, "api", …]` |
| Servidor | OpenCode Desktop debe estar abierto (API local); proceso `opencode-cli.exe serve` |
| Estado/log | `%APPDATA%\amiguito\state.json` y `%APPDATA%\amiguito\amiguito.log` |
| Carpeta del proyecto que vigila hoy | `C:/Users/Marco/Desktop/CURSO_THE_BRIDGE/web-personal-ejemplo` (~20 archivos) |
| Sesión de OpenCode | `ses_f09693680ffefbQqgidgh2VII8` (guardada en `state.json`) |

**DPI (crítico):** la app se declara consciente con `SetProcessDpiAwareness(2)` (`_init_dpi`)
y **nunca** debe fijar `tk scaling`. Tk mide las fuentes en *puntos* y las convierte con ese
valor; en 144 dpi el correcto es `1,998`. Estuvo fijado a `1.0` y dejaba toda la letra **a la
mitad** (14 pt salían 19 px en vez de 38). Cualquier constante de layout debe pasar por `S()`.

---

## 3. Mapa de `amiguito.py`

| Línea | Contenido |
|---|---|
| 39 | `log`, `load_state`, `save_state` (persistencia) |
| 78 | Paleta: `BG PANEL LINE TEXT DIM ACCENT WARN DANGER BUB_*`, `FONT = "Segoe UI"` |
| 99 | `_init_dpi()`, `SCALE`, `S(v)` |
| 125 | Constantes de layout: `WIDTH = S(556)`, `PET_H = S(264)`, `CHAT_H = S(250)`, `WRAP/SYS/DLG = S(400/404/440)`, `FRAME_MS = 16` |
| 133 | `PERMISSIONS`, `PERSONA`, `SKIP_DIRS`, `CODE_EXT`, `FILE_RE`, `MAX_FILE_BYTES = 40000`, `MAX_FILE_LINES = 400`, `_RUN_KW` |
| 176 | `find_opencode()`, `_parse_payload()` |
| 207 | `class Bridge` — cliente HTTP vía CLI (ver §4) |
| 278 | `extract_text()` |
| 289 | `_tool_phrase()` · 318 `activity_of()` · 368 `plain_md()` — los informes y el limpiado de markdown |
| 394 | `active_window_title()`, `foreground_pid()`, `guess_file_from_title()` |
| 434 | `class FileIndex` — índice de nombres (`_build`, `ensure`, `find`) |
| 490 | `read_excerpt()` (límite 40 000 B / 400 líneas), `block()` |
| 512 | Dibujo vectorial: `_superellipse`, `_vgrad`, `_blend` |
| 544 | `class Pet` — cuerpo, máscaras, glow, panel, `bob_dy`, `led_f`, `mouth_k`, **`signature()`**, **`render()`** |
| 828 | `WATCH()` → tupla RGBA, **código muerto** (no se llama en ninguna parte) |
| 834 | `class App` — interfaz, estado, red, animación |
| 1642 | `main()` — `excepthook` que loguea y muestra diálogo, `timeBeginPeriod(1)`, `tk.Tk()`, `App(root)`, `mainloop()` |

Métodos de `App` por bloques: UI `_build_ui` 882 · chips `_chip/_paint_chips` 995/1004 ·
geometría y arrastre 1015-1040 · chat `_restore_history/_add_bubble/_add_system/_wheel`
1042-1081 · estado `set_status/set_state` 1083 · conexión `_connect_worker` 1100,
`_poll_index` 1115 · envío `send` 1132, `_push_user` 1142, `_compose` 1154, **`_worker` 1193** ·
bomba de la cola **`_pump` 1296**, `_end_turn` 1338 · permisos **`_ask_permission` 1346** ·
chips-acción `toggle_auto/attach_selection/choose_project/new_chat` 1409-1454 ·
pastilla `hide_to_pill` 1455, `toggle_visibility` 1494, `quit` 1500 ·
persistencia `_save_state` 1509 · **`_poll_window` 1520** · **`_animate` 1551** · hotkey 1614.

---

## 4. Contrato con OpenCode (no está en el código, hay que saberlo)

Todo va por `Bridge.call(método, ruta, cuerpo)` → `cmd.exe /c opencode.cmd api … [--data json]`
con `creationflags=CREATE_NO_WINDOW` (`_RUN_KW`).

| Método | Ruta | Uso |
|---|---|---|
| GET | `/api/info` | versión; también sirve de *ping* |
| POST | `/api/session` | crea sesión `{title, location:{directory}, agent:"build", permissions:[…]}` → `data.id` |
| GET | `/api/session/{id}/message` | mensajes → **`{cursor, data:[…]}`**, paginado |
| POST | `/api/session/{id}/prompt` | envía texto y arranca el turno |
| GET | `/api/session/{id}/permission` | permisos pendientes (timeout 20 s → `[]`) |
| POST | `/api/session/{id}/permission/{rid}/reply` | `{decision: "once"\|"reject"}` |

**Forma de los mensajes** (fundamental para `activity_of`):

- La lista viene **del más reciente al más antiguo** → `_worker` reordena por `time.created`.
- `type` ∈ `user` | `assistant` | `idle` | …; los **`assistant`** traen en `content` partes
  `{"type":"text","text":…}`, `{"type":"reasoning",…}` y
  `{"type":"tool","name":"read|edit|grep|glob|bash|…","state":{"status":"pending|running|completed","input":{…}}}`.
  Ojo: el nombre va en **`name`**, no en `tool`.
- Cada paso del modelo es un mensaje con `[reasoning, text, tool]`; el **`idle` final** marca
  que el turno ha terminado (así lo detecta `_worker`).
- El `input` trae `path`/`filePath`, `pattern`/`query`, `command`, `url`… según la herramienta.

**Trampas documentadas:**

1. `shell: deny` en los permisos rompe el **tier gratuito** (403 `FreeTierError`, reproducido):
   por eso `shell` es `ask`, no `deny`.
2. La sesión compartida se usa también desde OpenCode Desktop; un `GET` es inocuo, pero **un
   `POST /prompt` añade mensajes a la sesión real**. Para analizar, lee; si necesitas probar
   un turno, crea una sesión aparte.
3. `Bridge.call` no reintenta: timeout 90 s (30 s en `info`), y cualquier error acaba en la
   bandeja como `offline`.

---

## 5. Hilos, cola y qué hilo toca qué

| Hilo | Qué hace |
|---|---|
| **Tk (principal)** | Toda la interfaz, `_pump`, `_animate`, `_poll_window`, `_poll_index` |
| `_worker` (por mensaje) | Compone, `prompt`, y sondea cada **1,2 s** (permisos y mensajes) |
| `_connect_worker` | `info()` + creación de sesión |
| Hotkey | `RegisterHotKey(Ctrl+Shift+A)` + bucle `GetMessage`; mete `("toggle", None)` en la cola |
| `FileIndex._build` | `os.walk` del proyecto |

**Regla de oro: nada del hilo de red toca Tk.** Todo pasa por `self.q` y lo consume `_pump`
cada **150 ms**. Tipos de mensaje de la cola:

| kind | efecto |
|---|---|
| `status` | cambia la línea de estado (color teal) |
| `notice` | igual + **`status_hold` = ahora + 5 s** (el sondeo de ventana no lo pisa) |
| `note` | línea en cursiva en el chat, **no** cierra el turno |
| `reply` | burbuja del muñeco, boca en movimiento, guarda, `_end_turn` |
| `sys` | línea en cursiva **y cierra el turno** |
| `error` | línea de error y cierra el turno |
| `offline` | punto rojo + mensaje + cierra el turno |
| `permission` | abre `_ask_permission` (modal con `wait_window`) |
| `persona` | empuja `PERSONA` como si fuera mensaje del usuario |
| `toggle` | muestra/oculta la ventana |

`_poll_window` (cada 2 s): si el primer plano **somos nosotros**, conserva el contexto y
reintenta a 700 ms; título vacío → 1 s; y **no escribe el pie** si hay turno en marcha,
si está offline o si `status_hold` sigue vigente.

---

## 6. Especificación de comportamiento (qué debe pasar, para checkear)

### 6.1 Pantalla, de arriba abajo

1. **Cabecera**: punto de estado + `amiguito` (16 pt) + botones `—` y `×`.
2. **Línea de estado** (13 pt): qué hace o qué estás viendo.
3. **Cara** vectorial (lienzo `PET_H`), arrastrable.
4. **Conversación** (`CHAT_H`), scroll con la rueda solo con el ratón encima.
5. **`escribiendo…`** (13 pt itálica): solo durante un turno.
6. **Entrada** (14 pt) + botón teal **`enviar`** (14 pt negrita).
7. **4 chips** (12 pt): `archivo` · `selección` · `carpeta` · `nueva charla`.

Ventana sin barra de título, siempre encima, tamaño marcado por el contenido
(hoy **832×1088** físicos en 2560×1440 @150 %).

### 6.2 Botones y chips

| Control | Comportamiento esperado |
|---|---|
| `—` | Se oculta y aparece la pastilla `◉ amiguito` en la misma posición. Arrastrar la pastilla la mueve; **soltar (o clic) restaura** la ventana. Con la pastilla no se dibuja animación (se comprueba cada 200 ms). |
| `×` | Guarda posición/estado/historial, desregistra la hotkey y sale limpio (no queda proceso). |
| `archivo` (alterna) | ON → chip teal; OFF → chip apagado. Deja línea en chat *«adjuntaré el archivo en el que estés»* / *«ya no adjunto el archivo activo»*. **Se persiste** (`auto_attach`). *Estado actual: OFF.* |
| `selección` | Se enciende en **ámbar una sola vez**: el siguiente mensaje pega el portapapeles (*«pegaré lo que tengas copiado en el próximo mensaje»*) y se apaga al enviar. |
| `carpeta` | Diálogo de directorio. Si cambia: proyecto nuevo, **sesión y chat a cero**, índice reconstruido, línea *«carpeta nueva: X»*, pie `reconectando…`, reconecta. |
| `nueva charla` | **Ignorado si `busy`** (sin aviso). Si no: sesión/historial/chat a cero, pie `empezando charla nueva…`, reconecta → crea sesión → se envía `PERSONA`. |
| Entrada / `enviar` | Enter o botón. **Vacío o `busy` → no hace nada**, sin feedback. |
| Arrastre | Cabecera (incluidos sus hijos), la cara y la línea de estado mueven la ventana. |
| `Ctrl+Shift+A` | Alterna pastilla ↔ ventana desde cualquier app. Si falla: log `no pude registrar ctrl+shift+a`. |

### 6.3 Piloto de la cabecera y pie de estado

Punto: **teal** reposo/conectado · **ámbar** pensando · **rojo** sin conexión.

Pie, secuencia de arranque:
`conectando con OpenCode…` → `conectado · opencode X.Y` → `indexando tu carpeta…` →
`listo · N archivos en la carpeta` (aguanta 5 s) → `viendo: archivo.py` (cada 2 s) o, si el
título no contiene un archivo reconocible, el título de la ventana en gris (máx. 60 car.).

Pie, durante un turno:
`adjuntando fichero` (0,45 s) → `hablando con OpenCode…` → `esperando la respuesta…` →
cada 1,2 s, de `activity_of()`: `leyendo X` / `editando X` / `buscando «…» en tu código` /
`ejecutando «…»` / `listando archivos de la carpeta` / `abriendo una web` /
`delegando en otro agente` / `pensando…` / `redactando la respuesta…` →
`respondido en N s` (5 s) → vuelve a `viendo: archivo`.
Si hay permiso pendiente: `esperando tu permiso…`.

### 6.4 Ciclo de un mensaje

1. Tu mensaje a la derecha, punto ámbar, `escribiendo…`, `busy = True`.
2. Composición (`_compose`): menciones `@ruta` → archivo activo (si el chip está ON) →
   portapapeles (si `selección` está ON). Cada archivo: `── ruta · N líneas ──\ncontenido`,
   recortado a 40 000 B / 400 líneas con *«… (N líneas omitidas) …»*.
3. Si hay adjunto: línea en cursiva `adjuntado: fichero · N líneas` + el pie lo cuenta.
4. El pie va contando etapas (§6.3).
5. Respuesta en burbuja izquierda **ya sin markdown** (`plain_md`: `**x**`→`x`,
   `` `c` ``→`c`, cercas fuera, `[t](u)`→`t (u)`). La boca se anima un tiempo proporcional a
   su longitud (`speak_until`), el punto vuelve a teal y desaparece `escribiendo…`.
6. Historial: se guardan los últimos 80, al arrancar se repintan los últimos 40.

**Mensajes de error (todos en cursiva en el chat):**

| Texto | Causa |
|---|---|
| `no llego a OpenCode: …` | el CLI no responde (además: pie `sin conexión · abre OpenCode Desktop`, punto rojo) |
| `no he podido responder: …` | el modelo falló; si es `provider.auth`, texto especial sobre el **tier gratuito** |
| `la ejecución terminó con «X»` | `idle.outcome` distinto de `succeeded` |
| `terminé de mirar, pero sin texto que contarte.` | turno sin texto de asistente |
| `se me ha quedado colgada la respuesta (timeout).` | pasados **240 s** |

### 6.5 Permisos

| Acción | Efecto |
|---|---|
| `*` | allow |
| `edit`, `shell`, `webfetch`, `external_directory` | **ask** (ventana del widget) |
| `read` sobre `*.env` / `*.env.*` | **deny** |

El diálogo sale encima de la ventana (`+40,+120`), topmost, no redimensionable; título según
acción (`Quiere modificar un archivo` / `ejecutar un comando` / `abrir una URL` /
`leer fuera de la carpeta`), detalle con la ruta o el comando. Botones **`no permitir`** y
**`permitir una vez`**; cerrar la ventana = rechazar; **180 s sin respuesta = rechazar**.
Decidido, el pie vuelve a `esperando la respuesta…`.

### 6.6 Historial y persistencia

`state.json`: `session_id`, `project`, `auto_attach`, `history` (máx. 80), `geometry`
(**solo se restaura la posición**: `re.search(r"\+(\d+)\+(\d+)")`; el tamaño lo marca el
contenido). `amiguito.log`: arranque, construcción del índice, `anim: X ms … -> Y fps` cada
250 frames, y cualquier excepción (hay `sys.excepthook` que además abre un diálogo).

---

## 7. Animación y rendimiento (ya optimizado, no revertir)

- Ritmo objetivo **60 fps** (`FRAME_MS = 16`), con `timeBeginPeriod(1)`.
- **`Pet.signature()`**: huella cuantizada de (estado, parpadeo, mirada, `bob`, `led_f` a
  0,05, `mouth_k` a 0,1). Si no cambia, **no se renderiza ni se crea `PhotoImage`** (ahorro
  de ~5-6 ms/frame). Fue la clave para pasar de 10 fps a 62.
- Presupuesto auto-ajustado: `budget = max(16, min(66, trabajo×1,35))` → si un frame pica se
  relaja y al siguiente vuelve a 60 sin atascar el hilo de Tk.
- Con la ventana en pastilla (`withdrawn`) **no se dibuja nada**; se reanuda en el propio frame.
- Recorte de rasgos con filtro **BOX** y lienzo `_feat` reutilizado (vs. LANCZOS, la mitad de coste).
- CLI sin consola (`_RUN_KW`): si se quitara, reaparecen ventanas de terminal al pensar.
- Medido en esta máquina: reposo ~7 % CPU, render 3-7 ms, 62 fps.

---

## 8. Cómo verificarlo

### 8.1 Pruebas existentes (scripts sueltos, **no** hay framework)

Están en el scratchpad de la sesión que las creó:

```
C:\private\tmp\claude-501\-Users-wwzz-Downloads-proxyclawd\88833871-9d1c-410a-8425-a5a54e5377ef\scratchpad\
```

Para llevártelas al proyecto:

```powershell
$sp = "C:\private\tmp\claude-501\-Users-wwzz-Downloads-proxyclawd\88833871-9d1c-410a-8425-a5a54e5377ef\scratchpad"
New-Item -ItemType Directory -Force "C:\Users\Marco\Documents\Default Project\mi-amiguito\pruebas" | Out-Null
Copy-Item "$sp\test_activity.py","$sp\test_reports.py","$sp\test_shot.py","$sp\test_md.py","$sp\shot_real.py","$sp\layout_real.py","$sp\dpi_probe.py","$sp\inspect_msgs.py" `
          "C:\Users\Marco\Documents\Default Project\mi-amiguito\pruebas\"
```

| Script | Qué comprueba | Tiempo |
|---|---|---|
| `test_activity.py` | compila el fichero + `activity_of()` con los **mensajes reales** de la sesión + medidas de fuente | ~5 s |
| `test_reports.py` | extremo a extremo con un **puente falso** (no toca tu sesión): timeline completo del pie, burbuja, línea `adjuntado:`, adjunto en el payload, `status_hold` | ~12 s |
| `test_shot.py` | captura la ventana + mide: cabe en pantalla, 4 chips en una fila, tamaño de fuente, ningún desbordamiento | ~5 s |
| `test_md.py` | 9 casos de `plain_md()` | <1 s |
| `shot_real.py <pid> <salida>` | captura la ventana de la app real **por PID** (es `overrideredirect`, no tiene título) | — |
| `layout_real.py` | vuelca el alto de cada zona de la ventana real | ~3 s |
| `inspect_msgs.py` | vuelca la forma real de los mensajes de OpenCode (partes `tool`, `state.input`) | ~5 s |
| `test_focus / test_idle / test_console / test_pause` | foco, CPU en reposo, ventanas de terminal, pausa con pastilla | — |

Pruebas de arranque de la app real:

```powershell
$p = Start-Process pythonw -ArgumentList "`"C:\Users\Marco\Documents\Default Project\mi-amiguito\amiguito.py`"" -PassThru
Start-Sleep 9
python "<scratchpad>\shot_real.py" $p.Id "<salida>.png"
Get-Content "$env:APPDATA\amiguito\amiguito.log" -Tail 15
Stop-Process -Id $p.Id
```

### 8.2 Trampas al verificar

1. **`read` de un PNG puede devolver una imagen cacheada o equivocada** (una vez devolvió otra
   cosa). Verifica con Pillow (tamaño, histograma, recuento de píxeles por zona) y/o pide la
   revisión visual con un **fichero de nombre nuevo**.
2. **PowerShell usa la barra invertida `` ` `` como escape**: no pegues código con comillas
   invertidas en `python -c`; escríbelo a un fichero.
3. La ventana no tiene barra de título → búscala por PID o con `EnumWindows`.
4. `python` (consola) y `pythonw` deben dar **el mismo tamaño de ventana**; si difieren, alguien
   ha vuelto a tocar el DPI o el scaling.
5. Al usar la app real, recuerda que su sesión es compartida: los `GET` no molestan, un
   `POST /prompt` sí.

---

## 9. Defectos y deudas conocidos

1. **`PERSONA` aparece como si la hubieras escrito tú**: al crear sesión se pega en el chat
   (burbuja derecha, alineada a la derecha) el párrafo de contexto. Funciona, pero confunde al
   mirar la interfaz. Solución fácil: mostrarlo como línea gris u ocultarlo.
2. **`choose_project` guarda el estado antes de vaciar el historial** → `state.json` conserva
   el historial viejo hasta el siguiente guardado (solo cosmético).
3. **Silencios sin feedback**: enviar con el campo vacío, enviar con un turno en marcha o
   pulsar `nueva charla` estando ocupado no producen ninguna respuesta visual.
4. **El índice no se actualiza solo**: `FileIndex.ensure()` solo reconstruye si cambia la raíz.
   Un fichero creado durante la sesión **no** se encuentra con `@mención` hasta reiniciar o
   cambiar de carpeta.
5. **`send()` no informa de a qué modelo se le manda** ni de cuánto contexto lleva; el usuario
   no puede saber si el archivo se adjuntó salvo por la línea en cursiva.
6. **`WATCH()` es código muerto** (línea 828).
7. **Los avisos en cursiva tienen poco contraste** (avisado en la revisión visual: gris medio
   sobre panel oscuro) y los iconos `×`/`—` también.
8. **Sin reintentos de red**: un fallo puntual del CLI acaba enseguida en `offline`.
9. **Textos de interfaz duros en español**, sin i18n; el `PERSONA` también.
10. **No hay tests automatizados dentro del proyecto**: todo vive en un scratchpad temporal.

---

## 10. Reglas para no romper nada

1. **Nunca** fijar `tk scaling` (deja la letra a la mitad en 150 %).
2. Toda medida de layout y toda fuente coherente con `S()` y con el DPI ya resuelto.
3. No tocar Tk desde un hilo que no sea el principal: siempre `self.q` → `_pump`.
4. No cambiar el orden de prioridad de `activity_of()` sin releer §4: los pasos son
   `[reasoning, text, tool]` y el `idle` final es el que cierra el turno.
5. `shell: deny` sigue prohibido (rompe el tier gratuito).
6. Mantener `_RUN_KW` (si no, ventanas de terminal) y `Pet.signature()` (si no, cae a ~10 fps).
7. Compilar siempre: `python -m py_compile amiguito.py`; y pasar `test_reports` + `test_shot`.
8. Antes de editar, mira si el usuario tiene la app **abierta**: el código ya cargado en
   memoria no se recarga (`Get-CimInstance Win32_Process | ? CommandLine -match amiguito`).

---

## 11. Líneas de análisis abiertas

Si tu encargo es evaluar la app, aquí hay carne:

- **UX de los no-op**: ¿debería haber feedback al enviar estando ocupado? ¿el chip `nueva charla`
  debería decir «espera a que termine»?
- **Confianza**: el usuario no ve qué modelo responde ni cuánto contexto se envió; ¿una línea
  tipo `gpt-x · 1 archivo · 240 líneas`?
- **Privacidad**: se manda el archivo entero (hasta 40 kB) al modelo sin confirmación extra;
  ¿avisar cuando el chip `archivo` está ON?
- **Markdown**: ya se limpia, pero los bloques de código pierden el formato; ¿burbuja
  monoespaciada con scroll propio?
- **Índice incremental** (defecto 4): `watchdog` o reconstrucción ligera tras cada turno.
- **Multi-monitor / DPI variable**: `PROCESS_PER_MONITOR_DPI_AWARE` está, pero `SCALE` se
  calcula una sola vez al arrancar → ¿qué pasa si arrastras a otra pantalla con otra escala?
- **Rendimiento en máquinas modestas**: 60 fps de render PIL continuo; ¿bajar a 30 cuando no
  hay interacción?
- **Accesibilidad**: contraste de avisos, tamaños de foco, sin lectores de pantalla.
- **Robustez de red**: reintentos con backoff, y distinguir «Desktop cerrado» de «tier gratis».
- **Estructura**: 1 679 líneas en un fichero; ¿partirlo (ui / pet / bridge / state) sin romper
  el lanzamiento por doble clic?

---

*Documento generado el 2026-10-02 a partir del estado real del código. Si cambias el comportamiento,
actualiza §6 y §9; si cambia el contrato con OpenCode, actualiza §4.*
