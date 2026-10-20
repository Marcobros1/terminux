# Amiguito — Visión, arquitectura y roadmap

> ⚠️ **DOCUMENTO OBSOLETO.** Esta es la versión 1. La especificación vigente es
> **`IDEAS A APLICAR v2.md`**. Si este y el v2 discrepan, **manda el v2**.
> Se conserva solo como histórico de la visión original.

## 1. Visión del proyecto

**Amiguito** es un compañero inteligente de escritorio para Windows.

Su objetivo no es ser simplemente un chatbot con una mascota encima de la pantalla, sino un **agente de escritorio que vive junto al usuario**, observa el contexto de trabajo, puede conversar, ayudar con tareas, proporcionar compañía y utilizar OpenCode como motor de razonamiento cuando necesita capacidades más avanzadas.

La idea central es:

> **Amiguito debe sentirse como un compañero que vive en el escritorio, no como una ventana de chat con un personaje dentro.**

El usuario es programador e ingeniero informático, por lo que el sistema debe estar especialmente bien integrado con el entorno de desarrollo: IDE, terminal, proyectos, archivos, Git, procesos y actividad relacionada con programación.

Sin embargo, la arquitectura debe ser suficientemente general para que Amiguito no quede limitado a la programación.

---

# 2. Estado actual

La versión actual es un widget flotante de escritorio desarrollado con Python, tkinter y Pillow.

La aplicación:

* funciona en Windows;
* permanece encima de otras ventanas;
* tiene un personaje vectorial animado;
* permite conversar con OpenCode;
* detecta la ventana activa;
* puede identificar el archivo que se está editando;
* puede adjuntar automáticamente el archivo activo;
* permite adjuntar una selección mediante el portapapeles;
* permite cambiar de proyecto;
* mantiene historial;
* tiene persistencia;
* tiene permisos para acciones de OpenCode;
* dispone de animación optimizada;
* utiliza una CLI de OpenCode para comunicarse con el servidor local.

La integración actual con OpenCode se realiza mediante:

```text
cmd.exe /c opencode.cmd api ...
```

y OpenCode Desktop debe estar abierto para proporcionar el servidor local.

La aplicación ya tiene una separación conceptual entre UI, comunicación con OpenCode, actividad del modelo, persistencia y personaje, aunque actualmente gran parte de la implementación continúa concentrada en `amiguito.py`.

El documento de contexto actual identifica también problemas conocidos como el índice no incremental, ausencia de reintentos de red, falta de tests permanentes y el tamaño creciente del archivo principal.

---

# 3. Cambio conceptual principal

La evolución del proyecto debe pasar de:

```text
Usuario
   ↓
Chat
   ↓
OpenCode
   ↓
Respuesta
```

a:

```text
                     ┌─────────────────┐
                     │     Usuario     │
                     └────────┬────────┘
                              │
                              ▼
                    ┌─────────────────┐
                    │     Amiguito    │
                    │    Companion     │
                    └────────┬────────┘
                             │
              ┌──────────────┼──────────────┐
              │              │              │
              ▼              ▼              ▼
          Entorno         Memoria        OpenCode
              │              │              │
              └──────────────┼──────────────┘
                             ▼
                         Decisiones
                             │
                             ▼
                        Comportamiento
```

El usuario no debería tener que iniciar una conversación para que Amiguito tenga presencia.

Puede:

* caminar;
* observar;
* descansar;
* mirar hacia una ventana;
* reaccionar a determinados acontecimientos;
* acompañar al usuario;
* detectar que algo está ocurriendo;
* ofrecer ayuda cuando tenga sentido;
* permanecer en silencio cuando no sea necesario intervenir.

---

# 4. Principio fundamental: presencia, no interrupción

La autonomía debe estar diseñada para no resultar molesta.

Amiguito no debe convertirse en un sistema que constantemente diga:

> "¿Necesitas ayuda?"

> "¿Quieres descansar?"

> "¿Quieres que haga esto?"

> "¿Quieres que haga aquello?"

La regla principal debe ser:

> **La opción por defecto es no molestar.**

El agente debe poder decidir explícitamente:

```json
{
    "action": "none"
}
```

La ausencia de acción es una decisión válida.

La presencia de Amiguito debe sentirse natural, tranquila y contextual.

---

# 5. Arquitectura general

La arquitectura objetivo debe dividirse en cinco grandes capas:

```text
┌──────────────────────────────────────────────┐
│                  AMIGUITO                    │
│       Personalidad / presencia / UI         │
├──────────────────────────────────────────────┤
│              COMPANION DIRECTOR              │
│       Decide cuándo hablar o actuar          │
├──────────────────────────────────────────────┤
│             CONTEXTO DEL USUARIO             │
│    Ventana · proyecto · tareas · hábitos     │
├──────────────────────────────────────────────┤
│                 CAPACIDADES                  │
│ OpenCode · archivos · Git · sistema · etc.  │
├──────────────────────────────────────────────┤
│                   WINDOWS                    │
└──────────────────────────────────────────────┘
```

---

# 6. Companion Director

El **Companion Director** debe ser uno de los componentes centrales del nuevo sistema.

Su función es recibir eventos y contexto y decidir qué debería hacer Amiguito.

No debe ser necesariamente un LLM.

Debe existir una jerarquía de decisiones:

```text
Evento
  ↓
Reglas locales
  ↓
Heurísticas
  ↓
¿Hace falta razonamiento?
  ↓
OpenCode
```

Esto evita realizar llamadas innecesarias al modelo.

---

# 7. Estados del Companion Director

El sistema puede utilizar estados internos como:

```text
IDLE
OBSERVING
THINKING
HELPING
CELEBRATING
WALKING
RESTING
WAITING
```

Estos estados no tienen que corresponder necesariamente a emociones reales.

Son estados de comportamiento.

Por ejemplo:

```text
IDLE
→ permanece tranquilo

OBSERVING
→ presta atención al contexto

THINKING
→ muestra comportamiento asociado a reflexión

HELPING
→ se centra en el usuario

CELEBRATING
→ reacciona positivamente a un éxito

WALKING
→ se desplaza por la pantalla

RESTING
→ duerme o permanece quieto

WAITING
→ espera una acción del usuario
```

---

# 8. Sistema de eventos

Para evitar que toda la lógica termine dentro de `App`, se debe introducir un **Event Bus**.

Ejemplo:

```text
EventBus
```

Eventos posibles:

```text
WindowChanged
FileChanged
UserIdle
UserActive
OpenCodeStarted
OpenCodeToolUsed
OpenCodeFinished
BuildFailed
BuildSucceeded
TaskCompleted
TimerElapsed
UserMessage
PermissionRequested
```

La arquitectura sería:

```text
Windows
   ↓
EventBus
   ↓
CompanionDirector
   ↓
Behaviour
   ↓
Pet
```

Y:

```text
OpenCode
   ↓
EventBus
   ↓
Context
   ↓
CompanionDirector
```

Esto permite añadir nuevas capacidades sin modificar continuamente el núcleo de la aplicación.

---

# 9. Inteligencia en tres niveles

## Nivel 0 — comportamiento local

No requiere IA.

Ejemplos:

* parpadear;
* mirar;
* caminar;
* sentarse;
* dormir;
* reaccionar al cursor;
* cambiar de expresión;
* detectar cambios de ventana;
* detectar inactividad.

Estas acciones deben ejecutarse localmente.

---

## Nivel 1 — heurísticas

Reglas simples que tampoco necesitan LLM.

Ejemplo:

```text
Si el usuario lleva mucho tiempo trabajando:
    considerar sugerir descanso.

Si una compilación falla varias veces:
    considerar ofrecer ayuda.

Si el usuario cambia a una aplicación de vídeo:
    reducir actividad.

Si vuelve al IDE:
    recuperar comportamiento de acompañamiento.
```

Estas reglas deben ser configurables.

---

## Nivel 2 — razonamiento mediante OpenCode

OpenCode debe utilizarse cuando la situación requiere interpretación.

Ejemplos:

```text
"¿Parece que el usuario está atascado?"

"¿Qué parece estar intentando hacer?"

"¿Este conjunto de errores parece estar relacionado?"

"¿Tiene sentido ofrecer ayuda?"
```

OpenCode actúa como **cerebro de razonamiento lento**, no como motor de cada pequeño comportamiento.

---

# 10. OpenCode como cerebro lento

No se debe convertir OpenCode en una dependencia de cada interacción.

La arquitectura deseada es:

```text
Amiguito
   │
   ├── comportamiento cotidiano → local
   │
   ├── decisiones simples → heurísticas
   │
   └── razonamiento complejo → OpenCode
```

Esto proporciona:

* menor latencia;
* menor consumo;
* menos dependencia del proveedor;
* mayor privacidad;
* comportamiento más predecible;
* animación fluida;
* menor cantidad de llamadas al modelo.

La experiencia ideal sería:

```text
Amiguito:
    "Necesito pensar esto."

          ↓

       OpenCode

          ↓

Amiguito:
    "Vale, ya sé qué hacer."
```

---

# 11. Context Manager

El agente debe tener una representación estructurada del entorno.

Por ejemplo:

```python
WindowContext(
    process="Code.exe",
    title="amiguito.py - mi-amiguito",
    category="IDE",
    project="mi-amiguito",
    file="amiguito.py",
    idle_seconds=13
)
```

Categorías posibles:

```text
IDE
BROWSER
TERMINAL
GAME
DISCORD
VIDEO
DOCUMENT
FILE_MANAGER
UNKNOWN
```

El contexto debe poder evolucionar hacia:

```text
SystemContext
```

que incluya:

```text
active_window
active_process
active_file
project
git_state
recent_events
user_activity
current_task
companion_state
```

---

# 12. Contexto estructurado para OpenCode

En lugar de enviar únicamente el mensaje del usuario, el agente debe poder construir un contexto estructurado.

Ejemplo:

```text
<companion_context>

time:
    10:43

active_application:
    Visual Studio Code

project:
    mi-amiguito

active_file:
    amiguito.py

recent_activity:
    - edited Pet.render
    - ran py_compile
    - changed AnimationController

user_state:
    active
    working_for: 47 minutes

companion_state:
    mood: calm
    behaviour: observing

</companion_context>
```

No todo el contexto debe enviarse siempre.

Debe existir algo equivalente a:

```text
minimal
normal
deep
```

para controlar cuánto contexto se proporciona al modelo.

---

# 13. Memoria

La memoria técnica actual de la aplicación debe mantenerse separada de la memoria del compañero.

Actualmente `state.json` contiene elementos como:

* sesión;
* proyecto;
* `auto_attach`;
* historial;
* geometría.

La futura arquitectura debería separar:

```text
state.json
```

de:

```text
memory/
```

Por ejemplo:

```text
memory/
├── preferences.json
├── projects.json
├── routines.json
├── recent.json
└── milestones.json
```

---

# 14. Memoria semántica

La memoria debe almacenar información útil y relativamente estable.

Ejemplo:

```json
{
    "project": "mi-amiguito",
    "facts": [
        "Está desarrollando una aplicación de escritorio",
        "Utiliza Python y tkinter",
        "Utiliza OpenCode como agente"
    ]
}
```

Debe evitarse guardar indiscriminadamente todo lo que ocurre.

La memoria debe ser:

* selectiva;
* interpretable;
* editable;
* limitada;
* útil para conversaciones futuras.

---

# 15. Memoria episódica

Además de hechos, Amiguito puede mantener acontecimientos relevantes.

Ejemplo:

```json
{
    "date": "2026-10-02",
    "event": "Terminó una mejora importante del sistema de animación",
    "importance": 0.72
}
```

Esto permitiría posteriormente:

> "La última vez que trabajamos en esto estabas intentando solucionar el sistema de animación."

sin enviar todo el historial anterior a OpenCode.

---

# 16. Sistema de estado emocional

Amiguito puede disponer de un estado emocional interno orientado al comportamiento.

Estados posibles:

```text
calm
curious
happy
concerned
sleepy
excited
supportive
```

No debe plantearse como una afirmación de que el agente tenga emociones reales.

Es un sistema de dirección de comportamiento.

Factores:

```text
user_activity
task_progress
time_since_break
recent_failures
recent_successes
time_of_day
interaction_frequency
```

Ejemplo:

```text
3 errores consecutivos
+
45 minutos trabajando
+
el usuario continúa intentando
```

puede producir:

```text
mood = supportive
```

y una intervención moderada:

> "Vale, esto está dando guerra. Si quieres, lo miramos juntos."

Mientras que un éxito puede provocar una reacción breve:

> "Ahí está."

y continuar con su comportamiento normal.

---

# 17. Sistema de ánimos

Las frases motivacionales no deben ser aleatorias.

El objetivo es que Amiguito responda al contexto.

Debe diferenciar entre:

```text
frustración
progreso
éxito
bloqueo
cansancio
inactividad
concentración
```

No debe utilizar constantemente frases genéricas como:

> "¡Tú puedes!"

La personalidad debe transmitir apoyo mediante:

* lenguaje;
* timing;
* animaciones;
* presencia;
* pequeñas reacciones;
* conocimiento del contexto.

---

# 18. Movimiento por la pantalla

La animación actual ya está optimizada y debe conservarse.

Especialmente:

```text
Pet.signature()
```

y la estrategia que evita renderizar cuando la imagen visual no cambia.

No se debe sacrificar este sistema al añadir comportamientos nuevos.

Sobre él debe construirse un sistema de movimiento.

Arquitectura:

```text
Pet
 ├── AnimationController
 ├── MovementController
 ├── LookController
 └── BehaviourController
```

---

# 19. Comportamientos del personaje

Comportamientos posibles:

```text
WANDER
FOLLOW_CURSOR
WATCH_CODE
SLEEP
SIT
LOOK_AT_WINDOW
HIDE
CELEBRATE
THINK
```

Estos comportamientos deben estar controlados por el Companion Director.

No deben ejecutarse siempre de forma determinista.

El personaje puede tener probabilidades y preferencias para evitar movimientos robóticos.

---

# 20. El escritorio como mundo

Amiguito no debería sentirse como una ventana tradicional.

Debe poder:

* caminar por los bordes de ventanas;
* sentarse sobre una barra;
* quedarse mirando el editor;
* esconderse detrás de una ventana;
* aparecer desde un lateral;
* dormir;
* mirar hacia el cursor;
* reaccionar a la ventana activa;
* cambiar de posición espontáneamente.

El objetivo es:

> **un personaje que vive encima del escritorio, no una ventana que contiene un personaje.**

---

# 21. Zonas semánticas de la pantalla

El sistema de movimiento puede definir zonas:

```text
desktop
taskbar
window_edge
corner
widget
```

Esto permite que el movimiento tenga sentido espacial.

Por ejemplo:

```text
caminar hasta el borde de VS Code
sentarse
mirar hacia el editor
```

en lugar de mover el personaje aleatoriamente por toda la pantalla.

---

# 22. Cursor

El cursor puede ser una fuente de contexto.

Amiguito puede:

* mirar hacia él;
* acercarse ocasionalmente;
* ignorarlo;
* reaccionar cuando pasa cerca;
* cambiar de comportamiento cuando el usuario interactúa con él.

No debe seguirlo constantemente.

La interacción debe parecer orgánica.

---

# 23. Contexto de aplicaciones

La detección actual de:

```text
active_window_title()
foreground_pid()
guess_file_from_title()
```

debe evolucionar hacia un sistema de clasificación.

Ejemplo:

```text
Code.exe
    → IDE

WindowsTerminal.exe
    → TERMINAL

chrome.exe
    → BROWSER

Discord.exe
    → DISCORD
```

El comportamiento de Amiguito puede cambiar según la categoría.

---

# 24. Focus Mode

Debe existir un modo de concentración.

Durante `FOCUS`:

* Amiguito habla poco o nada;
* reduce su movimiento;
* no genera interrupciones;
* observa el contexto;
* puede reaccionar únicamente a acontecimientos relevantes.

Por ejemplo:

```text
BUILD_FAILED
```

puede hacer que se acerque.

Después:

```text
BUILD_SUCCEEDED
```

puede generar una pequeña animación de celebración.

---

# 25. Sistema de tareas

Amiguito debería poder tener un pequeño sistema de tareas.

Ejemplo:

```text
Hoy

□ terminar sistema de animación
□ revisar README
□ hacer commit
□ buscar trabajo
□ gimnasio
```

Debe poder:

* dividir tareas;
* recordar tareas;
* marcar tareas como completadas;
* mostrar progreso;
* sugerir la siguiente tarea;
* detectar señales de que una tarea parece terminada.

No debe inventar tareas arbitrariamente.

---

# 26. Integración con Git

Para un usuario programador, Git debe ser una capacidad importante.

Amiguito podría conocer:

```text
branch:
feature/agent-memory

changes:
7 files

uncommitted:
3 files

last commit:
2h ago
```

Esto permitiría observaciones como:

> "Llevas varios cambios sin commit."

Y ofrecer acciones:

```text
[Revisar cambios]
[Preparar commit]
[Ignorar]
```

Las operaciones reales que modifiquen el repositorio deben seguir el sistema de permisos.

---

# 27. Diario de trabajo

Amiguito debería registrar determinados eventos relevantes.

Ejemplo:

```text
10:14
Has abierto amiguito.py

10:26
Has modificado Pet.render()

10:31
Compilación correcta

10:42
Llevas 48 minutos trabajando
```

Esto permite posteriormente preguntar:

> "¿Qué he hecho esta mañana?"

y obtener una respuesta basada en los eventos reales.

El diario debe ser selectivo para evitar almacenar información innecesaria.

---

# 28. Sistema de permisos

El sistema actual de permisos debe mantenerse como principio fundamental.

Debe distinguirse entre:

```text
OBSERVE
ASK
ACT
```

### OBSERVE

Acciones locales de lectura:

```text
leer título de ventana
leer proceso
leer estado de Git
leer archivos del proyecto
detectar actividad
```

### ASK

Acciones potencialmente destructivas o externas:

```text
modificar archivo
ejecutar comando
abrir URL
crear archivo
acceder fuera del proyecto
```

### ACT

Acciones locales, reversibles y seguras:

```text
animarse
moverse
cambiar expresión
guardar estado interno
crear notificación local
```

La regla debe ser:

> **Toda acción potencialmente peligrosa requiere confirmación explícita.**

---

# 29. Decisiones estructuradas

Cuando OpenCode tenga que tomar una decisión para Amiguito, la respuesta no debería ser únicamente texto libre.

El sistema debe poder utilizar una estructura como:

```json
{
    "action": "speak",
    "text": "¿Quieres que eche un vistazo?",
    "animation": "concerned",
    "priority": "low"
}
```

O:

```json
{
    "action": "animate",
    "animation": "happy"
}
```

O:

```json
{
    "action": "offer_help",
    "reason": "repeated_build_failures"
}
```

O:

```json
{
    "action": "none"
}
```

Esto separa:

```text
razonamiento
```

de:

```text
ejecución
```

y hace que el sistema sea mucho más controlable.

---

# 30. Arquitectura de proyecto propuesta

Cuando la aplicación crezca, `amiguito.py` debería dividirse.

Propuesta:

```text
amiguito/
│
├── main.py
│
├── app/
│   ├── application.py
│   ├── ui.py
│   ├── state.py
│   └── events.py
│
├── companion/
│   ├── pet.py
│   ├── animation.py
│   ├── movement.py
│   ├── behaviour.py
│   └── mood.py
│
├── agent/
│   ├── director.py
│   ├── context.py
│   ├── memory.py
│   └── decisions.py
│
├── opencode/
│   ├── bridge.py
│   ├── session.py
│   ├── messages.py
│   └── permissions.py
│
├── system/
│   ├── windows.py
│   ├── processes.py
│   ├── clipboard.py
│   └── git.py
│
└── tests/
```

Esta refactorización debe hacerse de manera progresiva.

No se debe combinar una gran refactorización estructural con decenas de nuevas funcionalidades sin pruebas.

---

# 31. Tests

Las pruebas actuales no deberían continuar dependiendo exclusivamente de un scratchpad temporal.

Deben incorporarse al proyecto.

Propuesta:

```text
tests/
├── test_activity.py
├── test_bridge.py
├── test_context.py
├── test_memory.py
├── test_pet.py
├── test_permissions.py
├── test_state.py
└── test_ui.py
```

También deben existir dobles de prueba:

```text
tests/fakes/
├── fake_opencode.py
├── fake_windows.py
└── fake_clock.py
```

Esto permitirá probar el comportamiento sin:

* abrir OpenCode real;
* modificar archivos reales;
* depender de ventanas reales;
* esperar tiempos reales.

---

# 32. Rendimiento

La animación debe conservar como requisito:

```text
objetivo: 60 FPS
```

Debe conservarse especialmente:

```text
Pet.signature()
```

La aplicación ya utiliza una estrategia de huella cuantizada para evitar renderizados innecesarios.

No debe eliminarse esta optimización.

También debe mantenerse:

```text
CREATE_NO_WINDOW
```

para evitar ventanas de consola durante la comunicación con OpenCode.

---

# 33. Multi-monitor y DPI

Actualmente el DPI se calcula al arrancar.

La evolución debe contemplar:

```text
monitor 1 → 100 %
monitor 2 → 150 %
monitor 3 → 125 %
```

El sistema debe recalcular correctamente el escalado cuando el personaje o la ventana cambien de monitor.

La regla existente sigue siendo obligatoria:

> Nunca utilizar `tk scaling` para solucionar el problema.

Las medidas de layout deben continuar pasando por el sistema `S()` correspondiente al DPI.

---

# 34. Red y OpenCode

La comunicación actual no tiene reintentos.

Debe añadirse una estrategia de:

```text
retry
↓
backoff
↓
retry
↓
offline
```

Además, deben distinguirse claramente situaciones como:

```text
OpenCode Desktop cerrado
```

de:

```text
error del proveedor
```

de:

```text
tier gratuito
```

de:

```text
timeout
```

de:

```text
sesión inválida
```

El usuario debe recibir información útil sobre cuál es el problema.

---

# 35. Transparencia

Amiguito debe informar cuando sea relevante de:

```text
modelo utilizado
archivos adjuntados
cantidad de contexto
acción que se está realizando
```

Ejemplo:

```text
OpenCode · 1 archivo · 240 líneas
```

Esto es especialmente importante porque actualmente el usuario no siempre puede saber exactamente qué contexto se está enviando.

---

# 36. Privacidad

Debe ser visible cuándo se está enviando información al modelo.

Si el archivo activo está siendo adjuntado automáticamente, el usuario debe poder saberlo claramente.

El sistema debe permitir configurar:

```text
qué archivos pueden enviarse
qué carpetas están excluidas
qué información forma parte del contexto
qué memoria se conserva
```

Los archivos sensibles deben mantenerse protegidos.

La política actual de evitar la lectura de:

```text
.env
.env.*
```

debe conservarse.

---

# 37. Markdown y respuestas

Las respuestas actuales se limpian para mostrarse como texto.

A medida que el sistema evolucione, debería existir soporte para diferentes tipos de contenido:

```text
texto normal
código
listas
acciones
avisos
resultados
```

Los bloques de código deberían disponer de una presentación monoespaciada y, si es necesario, scroll propio.

No todo debe convertirse en una burbuja de texto plana.

---

# 38. No-op y feedback

Los comportamientos que actualmente no producen feedback deberían revisarse.

Por ejemplo:

```text
enviar mientras está ocupado
```

podría mostrar:

> "Estoy terminando lo anterior."

Y:

```text
nueva charla mientras está ocupado
```

podría mostrar:

> "Espera un momento y empezamos otra."

El feedback debe ser breve y no interrumpir el flujo.

---

# 39. Internacionalización

La interfaz actualmente está escrita directamente en español.

Debe prepararse una capa de textos:

```text
i18n/
├── es.json
└── en.json
```

Esto debe afectar a:

* interfaz;
* mensajes;
* permisos;
* estados;
* errores;
* acciones.

La personalidad también debería poder tener configuración lingüística independiente.

---

# 40. Roadmap

## Fase 1 — estabilidad

Prioridad:

1. incorporar tests al proyecto;
2. crear EventBus;
3. separar contexto del sistema;
4. mejorar errores y reintentos de OpenCode;
5. separar persistencia técnica de memoria;
6. eliminar deudas técnicas importantes;
7. mantener rendimiento actual;
8. preparar la refactorización modular.

---

## Fase 2 — vida del personaje

Implementar:

1. `MovementController`;
2. `BehaviourController`;
3. `LookController`;
4. estados de comportamiento;
5. movimiento por zonas;
6. interacción ocasional con cursor;
7. comportamiento idle;
8. sueño;
9. celebración;
10. observación.

---

## Fase 3 — inteligencia contextual

Implementar:

1. `SystemContext`;
2. detección de aplicaciones;
3. eventos;
4. heurísticas;
5. `CompanionDirector`;
6. decisiones estructuradas;
7. contexto dinámico para OpenCode;
8. sistema `minimal / normal / deep`.

---

## Fase 4 — memoria

Implementar:

1. memoria semántica;
2. memoria episódica;
3. preferencias;
4. proyectos;
5. rutinas;
6. hitos;
7. diario de trabajo;
8. gestión y eliminación de memoria.

---

## Fase 5 — productividad

Implementar:

1. tareas;
2. recordatorios;
3. Git;
4. detección de progreso;
5. Focus Mode;
6. seguimiento de sesiones;
7. resumen de trabajo;
8. sugerencias contextuales.

---

## Fase 6 — personalidad

Implementar:

1. estados emocionales;
2. expresiones;
3. lenguaje contextual;
4. humor;
5. pequeñas reacciones;
6. voz opcional;
7. preferencias de personalidad;
8. comportamientos espontáneos;
9. memoria de interacciones significativas.

---

# 41. Prioridades absolutas

No todas las funcionalidades tienen la misma importancia.

Las prioridades arquitectónicas son:

```text
1. Estabilidad
2. No molestar
3. Rendimiento
4. Seguridad
5. Contexto
6. Inteligencia
7. Personalidad
8. Funcionalidades adicionales
```

Una funcionalidad nueva no debe romper las anteriores.

Especialmente:

* no tocar Tk desde hilos secundarios;
* no romper el sistema DPI;
* no eliminar `Pet.signature()`;
* no eliminar `CREATE_NO_WINDOW`;
* no romper el contrato de OpenCode;
* no ejecutar acciones peligrosas sin permiso;
* no convertir cada evento en una llamada al LLM.

---

# 42. Principio de diseño definitivo

La arquitectura completa debe perseguir esta experiencia:

```text
El usuario enciende el ordenador.

Amiguito está ahí.

No hace nada especial.

Camina un poco.
Mira alrededor.
Se sienta.

El usuario empieza a programar.

Amiguito observa.

El usuario consigue compilar.

Amiguito reacciona brevemente.

El usuario se atasca.

Amiguito detecta que algo ocurre.

Espera.

Si parece apropiado:

    "¿Quieres que lo miremos?"

El usuario acepta.

Amiguito utiliza OpenCode.

OpenCode analiza el problema.

Amiguito presenta la ayuda.

Después vuelve tranquilamente a su sitio.

El usuario continúa trabajando.

Amiguito sigue ahí.
```

La clave no es conseguir que Amiguito **haga muchas cosas**.

La clave es conseguir que **sepa cuándo hacerlas y cuándo no hacer nada**.

---

# 43. Arquitectura objetivo resumida

```text
                         ┌───────────────┐
                         │    WINDOWS    │
                         └───────┬───────┘
                                 │
                         ┌───────▼───────┐
                         │ SYSTEM MONITOR│
                         └───────┬───────┘
                                 │
                                 ▼
                         ┌───────────────┐
                         │   EVENT BUS   │
                         └───────┬───────┘
                                 │
              ┌──────────────────┼─────────────────┐
              │                  │                 │
              ▼                  ▼                 ▼
       Context Manager      Task Manager      Git Monitor
              │                  │                 │
              └──────────────────┼─────────────────┘
                                 ▼
                       ┌──────────────────┐
                       │ COMPANION        │
                       │ DIRECTOR         │
                       └────────┬─────────┘
                                │
                   ┌────────────┼────────────┐
                   │            │            │
                   ▼            ▼            ▼
              Behaviour      Memory       OpenCode
                   │                         │
                   ▼                         ▼
              Animation                 Reasoning
                   │
                   ▼
             ┌─────────────┐
             │   PET / UI  │
             └─────────────┘
```

El resultado final debe ser un sistema en el que **la interfaz gráfica, el agente, la memoria, el contexto y OpenCode sean componentes independientes pero coordinados**.

OpenCode proporciona capacidad de razonamiento.

El sistema local proporciona percepción, persistencia y comportamiento.

El Companion Director decide cuándo utilizar cada capacidad.

Y el personaje convierte todo ello en una experiencia de compañero de escritorio.
