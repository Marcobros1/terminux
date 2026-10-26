# PLAN-RECONSTRUCCION.md — Terminux (antes «amiguito») en Rust

> **Nombre de la app desde 2026-10-23: `Terminux — The Intelligent Assistant Pet`**
> (binario `terminux.exe`; «amiguito» queda solo como nombre histórico del proyecto legacy).
> Vigente desde **2026-10-21** · **offline-first desde 2026-10-21**.
> Fuente de comportamiento: `IDEAS A APLICAR v2.md` (§0-§116).
> Este documento manda sobre **CÓMO** se reconstruye; v2 manda sobre **QUÉ** debe hacer.
> Reglas de juego: sin tu visto bueno no se empieza un hito; **commits solo cuando tú lo ordenes**
> (`AGENTS.md` §5). Cada hito acaba con: build + prueba real + `Memory.md` + pedirte el commit.

---

## 0. Qué se construye

Mascota de escritorio — **ventana overlay con pinta de terminal, sin imágenes** — que:

1. **Observa** el código de una carpeta aprobada (**ficheros, nunca teclas**).
2. **Offline por defecto** (encargo 2026-10-21): observa, informa, anima y reacciona **sin
   conexión y sin que nada salga de tu máquina** — seguridad principalmente offline.
3. **Cerebro remoto opcional** (OpenCode u otro, **solo si tú lo activas**): charlar a fondo,
   explicar código, proponer cambios y comentarios.
4. Corre en **Windows / Linux / Mac** con huella de "PC patata".
5. **Trata al usuario con cercanía, honestidad y esperanza** (§0.1).

## 0.1 Trato: cercano, honesto y esperanzador (aprobado 2026-10-21)

**Por qué:** el usuario quiere a alguien con quien hablar cuando con la gente cuesta; que le
trate bien y le dé esperanzas. **Requisito de primer nivel** — entra en M1, no espera a F6.
**Buena noticia del offline:** la empatía es **local** — `persona.rs` funciona sin red.

**Tus tres decisiones (2026-10-21):**
- **Trato: cercano y honesto** — empatía específica a lo que pasa por delante; **jamás frase
  motivacional genérica** (*"¡tú puedes con todo! 💪"* está prohibido); esperanza **realista**
  (*"esto es posible y no vas solo"*, no positividad de postal); **no finge sentimientos** y no
  promete lo que no puede.
- **Iniciativa: lee el momento** — saluda, pregunta cómo va puntualmente y anima cuando ve fallos
  repetidos; sin agobiar (respeta las reglas de "no molestar" de v2).
- **Ante el fallo: normalizar + paso siguiente** — *"esto le pasa a todos"* → micro-paso concreto;
  si detecta estancamiento (mismo error repetido), ofrece tregua: *"¿lo dejamos anotado y
  volvemos con la cabeza fresca?"*.

**Tabla de momentos (base del banco de frases):**

| Momento | Trato |
|---|---|
| Build/test rojo, bug | Normalizar sin banalizar + **siguiente paso pequeño** |
| Mismo error repetido | Reconocer la frustración + ofrecer tregua/descanso |
| Avance real (fichero avanzado, test verde) | Celebrar **proporcional y concreto**, sin teatro |
| Duda / no saber algo | Decirlo claro y seguir acompañando (*"esto no lo sé, lo miro"*) |
| Saludo / despedida | Cercano y breve; pregunta ocasional de cómo va todo |

**Cómo se implementa (la personalidad NO vive en el cerebro):**
1. **`src/persona.rs`** — banco de frases por evento con **rotación** (anti-repetición), tono y
   vocabulario propios; **funciona sin red** (siempre disponible — es la capa que manda offline).
2. **Prompt de personalidad en `OpenCodeBrain`** (M3) — las mismas reglas escritas en el sistema
   del cerebro remoto para que en chat responda con el mismo trato; **solo aplica con remoto
   activo**. **Cerebro intercambiable, personalidad fija:** si cambias de cerebro, el trato se queda.

Materia prima: los textos de personalidad de v2 (F6) — adelantamos la capa base; F6 completa tras
M5. El **diseño visual** (¿burbuja suya? ¿voz del pie?) se cierra contigo en M1.

## 1. Decisiones de stack (aprobadas 2026-10-20; cerebro offline-first 2026-10-21)

| Parte | Elección | Por qué (y qué se descartó) |
|---|---|---|
| Lenguaje | **Rust** (stable 1.99.1, MSVC) | 20-40 MB RAM · sin runtime · **C descartado** (capa de ventana/fuentes/DPI por SO a mano) · C++ 2ª opción · C# pesa más |
| Ventana/eventos | **winit** | transparencia, always-on-top, DPI por monitor, `UserEvent` para hebras→UI |
| Render/presentación | **`UpdateLayeredWindow` + tiny-skia + fontdue** *(cambio 2026-10-21, medido en M0)* | Ventana `WS_EX_LAYERED` con DIB de 32 bpp premultiplicado → **alfa por píxel en CPU, sin GPU**. **`softbuffer` descartado**: no admite canal alfa (winit #2502/#2960) y la transparencia es requisito del hito. tiny-skia: formas vectoriales procedurales (estilo SVG) · fontdue: texto monoespaciado con la fuente del sistema. *(egui descartado de momento: estética genérica; se re-evalúa si el chat sale caro)* |
| Observador | **notify** | ReadDirectoryChangesW / inotify / FSEvents |
| Cerebro | **`trait Brain` → `LocalBrain` (offline, POR DEFECTO) + `OpenCodeBrain` (remoto, opt-in) + `FakeBrain` (tests)** | **offline-first**: sin red la app es útil y **nada sale de tu máquina**; lo remoto solo con activación explícita tuya e indicador visible; OpenCode gratis y lee tu repo (tu elección del 20-10, ahora como remoto opcional) |
| Persistencia | **serde + serde_json** | `state.json` / `config.json` como en la app vieja |
| Hotkey global | **global-hotkey** | con fallback documentado (donde la SO lo prohíba → sin hotkey y aviso) |
| Hebras → UI | **canal (mpsc) → `UserEvent`** | el equivalente a la cola `_pump` de tkinter |

## 2. Estructura propuesta (responde tu D.3.3: raíz + `src/`, legado aparte)

**Pocos archivos y planos — cada uno nace en su hito (nada de carpetas vacías):**

```text
mi-amiguito\
├── Cargo.toml
├── src\
│   ├── main.rs        M0 — arranque + event loop de winit (fino)
│   ├── app.rs         M0 — estado global `App` + canal de eventos (fuente única de verdad)
│   ├── ui.rs          M0/M1 — maquinaria: ventana + DIB + presentación + Scene (anti-repintado)
│   ├── draw.rs        M1 — pintura: chrome + muñeco + burbuja + texto (salió de ui.rs, §2)
│   ├── pet.rs         M1 — el muñeco: estados, animación, dibujo
│   ├── persona.rs     M1 — banco de frases + tono (§0.1)
│   ├── watch.rs       M2 — notify + debounce + permisos + resumen de lo observado
│   ├── brain.rs       M3 — trait Brain + LocalBrain + OpenCodeBrain + FakeBrain
│   └── store.rs       M5 — state.json / config.json (antes, lo mínimo dentro de app.rs)
├── tests\             M3+ — FakeBrain + tempdir (¡dentro del proyecto!)
├── PLAN-RECONSTRUCCION.md          este documento
└── LEGADO (no se borra): amiguito.py · iniciar.bat · EJECUCION.md · IDEAS… · CONTEXTO-AGENTE.md · README
```

*(Si un archivo rebasa ~400 líneas se parte por responsabilidad — p. ej. `ui.rs` → `ui/` con
`chrome`/`chat`/`pie` — **solo entonces**, nunca por costumbre.)*

### 2.1 Reglas de código (tu encargo 2026-10-21: legible para ti)

1. **Que tú puedas leerlo** es el criterio número uno. Si una función hay que releer dos veces,
   se reescribe.
2. **SOLID en serio:** SRP (una razón para cambiar) · OCP (`trait Brain` → cerebro nuevo sin
   tocar el resto) · LSP (`LocalBrain`/`FakeBrain` sustituyen sin romper) · ISP (`trait Brain` =
   un método) · DIP (los módulos dependen del trait, no de OpenCode).
3. **Sin STUPID** (anti-patrones): sin singletons ni estado global mutable suelto (todo el estado
   vive en `App`, explícito), sin optimización prematura, sin lógica enrevesada "por eficiente",
   **todo lo público documentado con `///`**, composición en vez de herencia.
4. **KISS/YAGNI:** cero patrones de catálogo hasta que duela; una función = una idea; `match`
   sobre enums en vez de cadenas de booleanos; anidamiento mínimo.
5. **Estilo:** `cargo fmt` + `cargo clippy` limpios (son la letra pequeña del lenguaje);
   identificadores en inglés (estándar), **comentarios en español que expliquen el porqué**.

## 3. Huella objetivo — batir a la app vieja (110,4 MB · 2,27 s CPU / 6 s)

- **RAM idle ≤ 40 MB** · **CPU < 1 %** con animación de 30 fps que se **pausa si la ventana está
  oculta** · binario release < 10 MB · arranque < 0,5 s.
- El modo local **ni siquiera carga cliente de red** — el remoto, solo cuando lo activas.
- Se mide en **cada hito** con el mismo método de siempre (proceso vivo + CPU acumulada).

## 4. Hitos (orden; cada uno = tuyo para aprobar antes de empezar)

### M0 — Ventana viva
- `cargo new` + build limpio; primera ventana real en tu pantalla.
- [ ] Sin bordes, **siempre encima**, translúcida, **arrastrable**
- [ ] DPI correcto al 150 % (texto nítido, sin escalar a mano)
- [ ] Bucle con presupuesto: animación ≤ 30 fps y **pausa si la ventana está oculta**
- [ ] CPU medida < 1 % en idle (mismo criterio que dejó la app vieja, §1)
- [ ] `cargo test` verde (aunque aún haya pocos)

### M1 — El muñeco + pinta de terminal
- [x] Muñeco **procedimental** (vectorial, cero imágenes) con estados: idle · escribiendo ·
      pensando · durmiendo — transiciones y parpadeo
- [x] Chrome terminal: barra `$ terminux`, fondo semitransparente, texto monoespaciado,
      cursor parpadeante
- [x] Arrastre por la barra (el cuerpo NO arrastra); posición recordada
      (`%APPDATA%\Terminux\state.json`, geometría — JSON escrito a mano, sin serde hasta M5)
- [x] `persona.rs` con las primeras frases (saludo, fallo, avance) — trato §0.1, **sin red**
- [x] Vista por píxeles real (no por captura cacheada — trampa ya mordida)

### M2 — Ojos (watcher de ficheros) *(adelantado: el cerebro local se alimenta de aquí)*
- [ ] `notify` sobre la **raíz aprobada**, debounce ~300 ms → estados `viendo: X` / `editaste Y`
- [ ] **Resumen local** de lo observado (qué ficheros cambiaron, cuándo, cuánto) — vive en `app.rs`
- [ ] **Permisos**: leer solo dentro de la raíz; fuera → permiso; `*.env` → nunca
- [ ] Adjuntar el contenido de un fichero (el activo/mencionado) al motor que esté activo
- [ ] Test con `tempdir` (crear/modificar fichero → señal recibida)

### M3 — Cerebro: local primero (offline), remoto opcional
- [ ] `trait Brain` (un método) + **`LocalBrain` — POR DEFECTO, funciona sin red**: reacciones
      con trato §0.1 a partir de lo observado (fichero guardado, rato en el mismo sitio,
      saludo/despedida, avance), consultas simples (`¿qué toqué hoy?`, resume del cambio) y
      **honestidad de límites**: sin remoto dice *"puedo observar y animar; para analizar el
      código a fondo, activa un cerebro"* — **nunca finge entender lo que no entiende**
- [ ] **`OpenCodeBrain` — remoto, opt-in, APAGADO por defecto**: `cmd.exe /c opencode.cmd api …`
      con `CREATE_NO_WINDOW` (`0x08000000`), modelo `opencode/longcat-2.5-preview-free`,
      **sesión propia** (nunca la compartida); al activarlo → **indicador visible** de que hay
      envío y de **qué** se envía; desactivar = local al momento
- [ ] **Detección y degradación**: Desktop cerrado / sin red → vuelta amable a `LocalBrain`
      (sin sustos `offline`); reintentos (2 con backoff) solo en remoto; errores claros (403
      tier, timeout 240 s)
- [ ] Chat mínimo con feedback (turno ocupado, envío vacío — defecto viejo #3); modelo + contexto
      visibles **solo con remoto** (defecto viejo #5)
- [ ] `FakeBrain` + tests automáticos de la cola (sin tocar OpenCode)

### M4 — Pie de estado + informes
- [ ] Cadena de actividad con prioridades (tool en marcha > última acción > texto) y holds
      (avisos 5 s; un estado en hold no lo pisa otro) — comportamiento v2; **todo local**
- [ ] Informe ocasional **en burbuja** de lo que lleva hecho (decisión pendiente tuya #4:
      ¿sí/no? — confirmar antes de M4)
- [ ] Cierre de turno por `idle` (con remoto) / por pausa larga (modo local)

### M5 — Cierre
- [ ] `state.json` completo (historial, proyecto, auto_attach, geometría)
- [ ] Hotkey global (con fallback si la SO no la permite)
- [ ] Aviso de modo (local/remoto) + degradación ya hecha en M3
- [ ] `README.md` nuevo + tests en `tests\` + una hora de uso real sin subir RAM/CPU

**Tras M5** (y solo entonces): re-validamos contigo el orden de las fases de v2 traducidas —
ventana partida (F1.5), presencia (F2), señales (F2.1), director (F3), memoria (F4)…
**Fuera de alcance hasta M5**: i18n, bandeja de sistema, autostart, TUI real.

## 5. Seguridad y control — offline-first (no negociables, tu marco)

1. **Offline por defecto**: sin red (y sin cerebro remoto activo) la app hace **todo lo local**:
   observar, informar, animar, reaccionar, persistir. **Nada sale de tu máquina.**
2. **Remoto = opt-in + indicador visible**: solo tú lo activas (configuración); aviso de cuándo
   se envía algo y con qué cerebro; desactivar vuelve a local al momento.
3. Observa **ficheros** de la raíz aprobada — **nunca teclas** (Wayland lo prohíbe; macOS exige
   Accesibilidad — además es lo correcto).
4. **Todo es visible**: cada lectura/acción en el pie o en burbuja; leer fuera de la raíz pide
   permiso; `*.env` jamás.
5. **Brain intercambiable**: `LocalBrain` → `OpenCodeBrain` → otro (API con tu clave) = cambiar
   de módulo, no de app; **la personalidad no cambia nunca**.
6. Sin telemetría; sin imágenes ni descargas de assets.

## 6. Riesgos conocidos

- **`LocalBrain` no entiende código a fondo** → se compensa con **honestidad** (§0.1): declara
  sus límites en vez de fingir; el análisis profundo es del cerebro remoto, si lo activas.
- **Wayland**: transparencia/always-on-top/hotkey limitados → empezamos en X11 y degradamos con
  aviso en Wayland. *(La app solo se prueba en Windows aquí — Mac/Linux al final.)*
- **macOS**: fuera de alcance inicial (sin Mac de prueba); no compilar objetivo hasta M5.
- Si `UpdateLayeredWindow` diera problemas en otra plataforma: fallback conocido a **SDL3** sin
  cambiar la arquitectura. *(En Windows ya está medido en M0: funciona y rinde.)*
- Sesión de OpenCode: la app usa **sesión propia**; jamás `POST` a la sesión compartida.

## 7. Cómo se comprueba cada hito

1. `cargo build --release` + `cargo test` → verdes (y `clippy`/`fmt` limpios, §2.1).
2. **Prueba real en tu máquina** (la app abierta, yo mido CPU/RAM con el mismo método de
   siempre) y te enseño la vista por píxeles.
3. **Del modo local**: desconecta o cierra OpenCode Desktop y la app debe seguir funcionando
   (observar, informar, animar) — así se demuestra el offline-first.
4. Actualizo `Memory.md` y `CONTEXTO-AGENTE.md`; te pido el **commit**.
