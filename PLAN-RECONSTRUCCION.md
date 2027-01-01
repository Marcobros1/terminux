# PLAN-RECONSTRUCCION.md — Terminux, The Intelligent Assistant Pet

> Vigente desde **2026-10-21** · reconstruido el **2026-11-01** con la hoja de ruta del dueño.
> Fuente de comportamiento: `IDEAS A APLICAR v2.md` (solo lo que siga vigente; ver §8).
> Este documento manda sobre **CÓMO** se construye; v2 sobre **QUÉ** debe hacer.
> Reglas de juego: sin orden explícita no se empieza un hito; **commits solo cuando el dueño lo ordena**
> (`AGENTS.md` §5). Cada hito acaba con: build + prueba real + `Memory.md` + pedir el commit.

---

## 0. Qué se construye

Mascota de escritorio — **ventana overlay con pinta de terminal, sin imágenes externas** — que:

1. **Observa** los ficheros de una carpeta que el usuario autoriza (**ficheros, nunca teclas**).
2. **Funciona sin conexión y no envía nada fuera de la máquina.** Esta regla es absoluta: no hay
   cerebro remoto, ni telemetría, ni llamadas de red en ninguna versión planificada.
3. **Acompaña**: avisa de salud (agua, descansos, ejercicios oculares), guía los ejercicios con
   animación, personaliza y reproduce música elegida por el usuario.
4. **Aconseja** en código y en la vida cuando sea lo bastante inteligente, **sin salir de la máquina**.
5. Corre en Windows (ahora) y, más adelante, Linux y macOS. Huella de «PC patata».
6. **Trata al usuario con cercanía, honestidad y esperanza** (§0.1).

## 0.1 Trato: cercano, honesto y esperanzador (aprobado 2026-10-21)

**Por qué:** el usuario quiere a alguien con quien hablar cuando con la gente cuesta; que le trate bien
y le dé esperanzas. Requisito de primer nivel. La empatía es **local**: `persona.rs` funciona sin red.

**Decisiones:**
- **Trato cercano y honesto:** empatía específica a lo que pasa; **jamás frase motivacional genérica**
  (*"¡tú puedes con todo! 💪"* está prohibido); esperanza **realista**, no positividad de postal;
  **no finge sentimientos** y no promete lo que no puede.
- **Lee el momento:** saluda, pregunta puntualmente y anima cuando ve fallos repetidos; sin agobiar.
- **Ante el fallo: normalizar + paso siguiente:** *"esto le pasa a todos"* → micro-paso concreto; si hay
  estancamiento, ofrece tregua.

**Tabla de momentos (base del banco de frases):**

| Momento | Trato |
|---|---|
| Build/test rojo, bug | Normalizar sin banalizar + **siguiente paso pequeño** |
| Mismo error repetido | Reconocer la frustración + ofrecer tregua |
| Avance real | Celebrar **proporcional y concreto**, sin teatro |
| Duda / no saber algo | Decirlo claro y seguir acompañando |
| Saludo / despedida | Cercano y breve |

**Cómo se implementa:** `src/persona.rs`, banco de frases por evento con rotación anti-repetición.
Sin red, siempre disponible. Las frases son provisionales y se cambian sin coste.

## 1. Decisiones de stack

| Parte | Elección | Motivo |
|---|---|---|
| Lenguaje | **Rust** (stable, MSVC) | Huella pequeña, sin runtime. C descartado (ventana/DPI a mano); C# pesa más. |
| Ventana | **winit 0.30** | Transparencia, siempre encima, DPI por monitor, eventos de usuario. |
| Presentación | **`UpdateLayeredWindow` + tiny-skia + fontdue** | Alfa por píxel en CPU, sin GPU. `softbuffer` descartado: no admite alfa. |
| Observación de ficheros | **`notify` 8.2.1**, `default-features = false` | Avisos nativos del sistema, sin sondeo. Aprobada 2026-10-29. |
| Persistencia | JSON escrito a mano (M1); **serde** cuando haya config real (H4) | Sin dependencias hasta que hagan falta. |
| Audio (H4) | **Pendiente de elegir**; se explicará antes de entrar en `Cargo.toml` | Regla §B.3 #14. |
| Hebras → UI | Canal + `EventLoopProxy` de winit | Nada toca la UI desde otro hilo. |

**Regla de dependencias (aprobada 2026-10-21):** toda dependencia nueva se explica al dueño **antes**
de entrar en `Cargo.toml`: qué hace, por qué no a mano, quién la mantiene, coste.

## 2. Estructura del código

Ficheros planos; cada uno nace en su hito. Si un fichero rebasa ~400 líneas se parte por responsabilidad.

```text
src\
├── main.rs      arranque y bucle de winit
├── app.rs       estado global `App` (única fuente de verdad)
├── ui.rs        maquinaria: ventana, DIB, presentación
├── draw.rs      pintura: chrome, búho, burbuja, texto
├── pet.rs       búho: estados, parpadeo, dibujo ASCII
├── persona.rs   banco de frases con rotación (§0.1)
├── watch.rs     observación: filtro de privacidad, debounce, adaptador de notify   (H1)
├── health.rs    recordatorios de salud y ejercicios guiados                         (H2)
├── music.rs     reproducción de una carpeta elegida y datos de álbum                (H4)
└── store.rs     state.json / config.json con serde                                  (cuando haga falta)
```

**Reglas de código** (encargo 2026-10-21): legible para el dueño por encima de todo. SOLID con criterio;
KISS/YAGNI; sin singletons ni estado global mutable (todo en `App`); `///` en lo público; comentarios en
español que expliquen el porqué; `cargo fmt` y `clippy -D warnings` limpios; identificadores en inglés.
Sin patrones de catálogo hasta que duelan. Tests en cortes verticales (`tdd`): un test en rojo, la
implementación mínima, repetir.

## 3. Huella objetivo

- RAM ≤ 40 MB · CPU < 1 % en reposo · binario release < 10 MB · arranque < 0,5 s.
- Referencia a batir: la app vieja, 110,4 MB y 2,27 s de CPU en 6 s.
- Se mide en cada hito con el mismo método: proceso vivo + CPU acumulada + RAM.
- Con la ventana oculta no se pinta nada.

## 4. Hitos

El dueño fijó este orden el 2026-11-01. Cada hito se aprueba antes de empezar el siguiente.

### Hecho

- **M0 — Ventana viva.** Overlay sin bordes, siempre encima, translúcido, arrastrable, DPI 150 %, ≤30 fps con pausa.
- **M1 — El búho y su voz.** Búho ASCII con estados (idle, escribiendo, pensando, durmiendo), barra
  `$ terminux`, arrastre por la barra, geometría recordada, saludos rotativos, `×` cierra, no roba foco.

### H1 — Observar ficheros *(en curso: M2 del spec `PLAN-M2.md`)*

Objetivo del dueño: crear, modificar y borrar ficheros de la carpeta autorizada; las modificaciones pasan
por un retardo para absorber los autoguardados.

- [x] Filtro de privacidad puro (`is_path_allowed`): raíz, excluidos, sensibles, lista de extensiones.
- [x] Debounce puro (`Debouncer`): 300 ms de silencio, tope de 2 s, transiciones de §6.3.
- [x] Mapeo de eventos de `notify` (`change_kind_of`), renombrados incluidos.
- [x] Comprobación de la raíz al arrancar (`check_root`): ausente, fichero o enlace se rechazan. 3 tests.
  Los tests usan `TempFolder` (solo std, en `%TEMP%`, se borra al salir). Decisión del dueño: sin crate `tempfile`.
- [x] Adaptador `notify` (`watch::start` → `Watcher`): `recommended_watcher` + filtro + `change_kind_of` +
  `Debouncer`, en un hilo propio que se detiene al soltar el `Watcher`. 7 tests de integración con
  disco real (crear, modificar, borrar, renombrar, privacidad, cierre, raíz inexistente).
  Pendiente de corte propio: el evento `Both` de renombrado (ver nota abajo).
- Nota: en `notify` un renombrado puede llegar como un único evento `Both` con dos rutas. El mapeo actual
  lo ignora. Hay que tratarlo como borrado del primer camino y creado del segundo, con test en rojo primero.
- Decisiones de implementación (2026-11-01, respondidas por el dueño):
  - **Carpeta desaparece durante la ejecución:** burbuja «Ya no encuentro la carpeta que me diste» y el
    búho queda en reposo. Sin estado visual nuevo y sin reintentos.
  - **Ruta inválida al arrancar** (`--watch-root` no existe o no es carpeta): aviso en burbuja, sin diálogo
    de Windows. La app sigue funcionando sin observar.
- [ ] Resolver `Removed → Created` con `exists()` al emitir (decisión A, confirmada).
- [ ] Argumento `--watch-root <ruta>`; sin argumento la app sigue sin observar.
- [ ] Hilo de `notify` → `EventLoopProxy` → `user_event` en `App`.
- [ ] Cooldown de 10 s y burbuja ocupada (decisiones de `app.rs`).
- [ ] Frases de creado, guardado, borrado y raíz perdida (anexo A de `PLAN-M2.md`, provisionales).

**Privacidad de H1:** solo nombres y tipos de evento; nunca contenido. Un nombre no admitido nunca
llega a la burbuja. Sin red. Detalle en `PLAN-M2.md` §5.

### H2 — Salud y ejercicios guiados

Objetivo del dueño: consejos de salud de vez en cuando (beber agua, descansos, ejercicios oculares).
En los ejercicios, **el búho acompaña al usuario, animado, y lo guía paso a paso**.

- Investigar antes de implementar: qué recordatorios son útiles y seguros (p. ej. regla 20-20-20 para la
  vista, pausas de movilidad, hidratación) y con qué frecuencia no molestan.
- Recordatorios configurables y **fáciles de silenciar**; sin sonido por defecto.
- Ejercicios guiados: el búho muestra cada paso en la burbuja, con su animación, y avanza según el tiempo
  o según el usuario pulse.
- Todo local. La hora y los contadores se guardan solo en `state.json`.
- **Propuesta de investigación pendiente de tu visto bueno** antes de codificar.

### H3 — Personalización y gamificación

Objetivo del dueño: que tener la mascota sea divertido. Ideas por investigar y proponer antes de implementar.

- Propuestas a valorar: colores y accesorios del búho, rachas de descansos cumplidos, logros locales,
  frases desbloqueables. Todo local, sin cuentas ni clasificaciones online.
- Se presentan al dueño como lista corta con coste de cada una; él elige.

### H4 — Música de una carpeta elegida

Objetivo del dueño: reproducir música de una carpeta que el usuario elija. Si el fichero trae datos de
álbum, mostrarlos en otra ventana animada.

- **Carpeta elegida por el usuario**, con permiso explícito. Nada fuera de ella.
- **Audio = dependencia nueva.** Se elegirá la crate y se explicará antes de entrar en `Cargo.toml`.
  Esto revoca la regla anterior «sin sonidos»: el dueño lo ha aprobado para H4.
- **Datos de álbum:** leer etiquetas es leer contenido de ficheros. Requiere permiso propio, distinto del de
  observación, limitado a la carpeta de música. Solo se leen las etiquetas, nunca el audio completo.
- Ventana de álbum animada: segunda ventana overlay, con la misma maquinaria de `ui.rs`.
- Controles mínimos: reproducir, pausar, siguiente. Sin red.

### H5 — Consejos de código y de vida

Objetivo del dueño: que el búho sea lo bastante inteligente para dar consejos en el código y, con el tiempo,
consejos de vida. Es la tarea más compleja.

- **Offline estricto:** sin envío de código, rutas, ficheros ni texto a ningún servicio. El análisis es
  local. Esta decisión revoca la idea anterior de un cerebro remoto opt-in.
- **Consejos de código:** basados en lo que el búho observa (qué fichero cambia, con qué frecuencia,
  patrones de error si el usuario los ejecuta localmente). Sin enviar contenido.
- **Consejos de vida:** datos personales sensibles. Se guardan solo en local, con el usuario decidiendo qué
  se registra y poder borrarlo entero. No se envía nada.
- **Honestidad de límites (§0.1):** si algo supera lo que puede analizar en local, el búho lo dice y no
  finge entenderlo.
- Antes de implementar: un documento de diseño propio con alcance, datos que se guardan y criterios de
  aceptación, aprobado por el dueño.

## 5. Seguridad y privacidad (no negociables)

1. **Sin red.** Ningún hito puede abrir conexiones ni enviar datos. Se comprueba con búsqueda de código
   de red en `src\` antes de cada commit.
2. **Solo ficheros, nunca teclas.** Sin hooks de teclado ni captura de pantalla.
3. **Permisos explícitos y separados:** observar (H1), leer etiquetas de música (H4) y registrar salud (H2 y
   H5) son permisos distintos. Cada uno con su alcance y su forma de revocarlo.
4. **Lo observado no se lee por defecto:** la detección de cambios no autoriza leer contenido.
5. **Datos del usuario en local:** `state.json` y lo que cuelgue de él. Borrables por el usuario.
6. Sin telemetría. Sin descargas de assets. Sin autostart ni registro de Windows.

## 6. Riesgos conocidos

- **`notify` y otros SO:** en Linux y macOS el backend cambia. Hay que revisarlo al portar.
- **Autoguardados muy frecuentes:** el debounce de 300 ms con tope de 2 s puede no bastar en algunos
  editores. Se ajusta con pruebas reales.
- **Audio (H4):** la crate elegida debe funcionar en Windows sin instalar nada aparte.
- **Consejos de vida (H5):** el riesgo es dar consejos que parezcan médicos. El búho no diagnostica ni
  sustituye a profesionales; se redacta con eso en mente.
- **Win32 y foco:** `WS_EX_NOACTIVATE` y el arrastre dependen de Windows; cualquier cambio se prueba en
  pantalla real.

## 7. Cómo se comprueba cada hito

1. `cargo build --release`, `cargo test`, `cargo fmt -- --check` y `cargo clippy --all-targets -- -D warnings`
   en verde. Lo mismo corre en GitHub Actions (`.github/workflows/ci.yml`).
2. **Prueba real en pantalla:** la app abierta, medición de RAM y CPU, captura verificada por píxeles.
3. **Prueba de privacidad:** búsqueda de código de red en `src\` sin resultados.
4. `Memory.md` actualizado y commit pedido al dueño.

## 8. Qué sale de `IDEAS A APLICAR v2.md`

La especificación v2 describe una versión anterior con cerebro remoto, Director, memoria y sesiones de
OpenCode. Esas partes quedan **descartadas** por la decisión offline estricta de 2026-11-01.

- **Vigente:** el trato y la personalidad (§0.1 de este plan), las reglas de no interrumpir y el orden
  de prioridad de avisos cuando lleguen a H2.
- **Descartado:** todo lo que envía datos fuera (OpenCode, sesiones remotas, permisos de shell o
  edición automáticos), el Director y la memoria semántica.

## 9. Riesgos de la reconstrucción y lecciones

- Partir de la app anterior ha servido para fijar el comportamiento; **no** se copia código de ella.
- Los cambios grandes se hacen por cortes pequeños, con prueba real en cada uno.
- Cualquier decisión que revoque otra se anota en `Memory.md` y en este plan la misma tarde.
