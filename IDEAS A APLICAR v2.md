# Amiguito — Especificación ejecutable, arquitectura y roadmap

> **Estado:** especificación de diseño e implementación
> **Fecha:** 2026-10-02
> **Proyecto:** `C:\Users\Marco\Documents\Default Project\mi-amiguito\`
> **Base:** estado real de `amiguito.py` + revisión arquitectónica del proyecto
> **Objetivo:** evolucionar Amiguito desde un widget de chat con personaje a un compañero de escritorio inteligente, contextual, no intrusivo y capaz de actuar de forma autónoma dentro de límites explícitos.

---

# 0. Propósito de este documento

Este documento no es solamente una colección de ideas.

Debe servir como **especificación de implementación** para cualquier agente que trabaje sobre el proyecto.

La regla fundamental es:

> **No implementar una idea importante únicamente porque esté descrita conceptualmente. Antes hay que definir de dónde salen los datos, qué señal produce, quién la consume y cómo se demuestra que funciona.**

Cada funcionalidad importante debe poder describirse mediante:

1. **Qué hace.**
2. **De dónde obtiene los datos.**
3. **Qué señal o evento produce.**
4. **Quién consume esa señal.**
5. **Qué acciones puede provocar.**
6. **Qué permisos necesita.**
7. **Cómo se verifica.**
8. **Qué cosas no debe hacer.**

El objetivo no es construir rápidamente muchas abstracciones.

El objetivo es construir un sistema pequeño que pueda crecer sin convertirse en un conjunto de estados desconectados y llamadas arbitrarias a OpenCode.

---

# 1. Visión

Amiguito debe evolucionar de:

```text
usuario
   ↓
chat
   ↓
OpenCode
   ↓
respuesta
```

a:

```text
                    ┌──────────────────────┐
                    │      ESCRITORIO      │
                    │ ventanas / archivos  │
                    │ cursor / actividad   │
                    │ git / tiempo         │
                    └──────────┬───────────┘
                               │
                               ▼
                    ┌──────────────────────┐
                    │      CONTEXTO        │
                    │ señales / eventos    │
                    └──────────┬───────────┘
                               │
                    ┌──────────▼───────────┐
                    │      DIRECTOR        │
                    │ decide si hacer algo │
                    └──────┬───────┬───────┘
                           │       │
                    local  │       │ OpenCode
                           │       │
                           ▼       ▼
                    comportamiento razonado
                    inmediato       profundo
                           │       │
                           └───┬───┘
                               ▼
                    ┌──────────────────────┐
                    │      AMIGUITO        │
                    │ habla / se mueve     │
                    │ observa / espera     │
                    └──────────────────────┘
```

La diferencia fundamental es que Amiguito **no debe reaccionar a todo**.

Debe tener criterio sobre cuándo:

* observar,
* animarse,
* moverse,
* hablar,
* preguntar,
* ayudar,
* razonar,
* actuar,
* o simplemente no hacer nada.

---

# 2. Principio rector

> **La característica principal de Amiguito no es hacer muchas cosas. Es saber cuándo hacerlas y cuándo no hacer nada.**

La opción por defecto del sistema es:

```text
NONE
```

No hablar.

No llamar al modelo.

No mover innecesariamente el personaje.

No abrir ventanas.

No pedir permisos.

No interrumpir.

Una acción autónoma debe justificar su existencia mediante contexto real.

---

# 3. Estado actual

La implementación existente es un widget flotante de Windows basado en:

* Python 3.9.13
* tkinter 8.6
* Pillow 11.3.0
* Windows 10/11
* dibujo vectorial mediante Pillow
* OpenCode CLI/API local
* una única ventana `Tk`
* un único fichero principal `amiguito.py`

La implementación actual ya tiene varias piezas que funcionan y **no deben reescribirse sin necesidad**:

* cliente de OpenCode;
* sistema de permisos;
* detección de ventana activa;
* `FileIndex`;
* composición de contexto;
* actividad de OpenCode;
* persistencia;
* chat;
* animación;
* `Pet.signature()`;
* sistema de cola entre workers y Tk;
* gestión DPI;
* hotkey global;
* modo pastilla;
* pruebas temporales.

El objetivo es **evolucionar la implementación**, no tirar el trabajo existente.

---

# 4. Reglas absolutas de compatibilidad

Estas reglas tienen prioridad sobre cualquier mejora futura.

## 4.1 DPI

Nunca utilizar:

```python
root.tk.call("tk", "scaling", ...)
```

La aplicación ya utiliza DPI awareness mediante:

```text
SetProcessDpiAwareness(2)
```

y:

```text
S(v)
```

Toda geometría visual debe seguir el sistema existente.

No introducir una segunda estrategia de escalado.

---

## 4.2 Tkinter y threads

Tkinter solo puede tocarse desde el hilo principal.

Los workers:

```text
worker
   ↓
Queue
   ↓
_pump()
   ↓
Tk
```

Nunca:

```text
worker
   ↓
Tkinter
```

---

## 4.3 OpenCode

Mantener:

```text
_RUN_KW
```

incluyendo:

```text
CREATE_NO_WINDOW
```

para evitar terminales visibles durante llamadas.

---

## 4.4 Animación

Mantener:

```text
Pet.signature()
```

como mecanismo de reducción de renders.

No reemplazarlo por un render completo por frame sin medir primero.

---

## 4.5 OpenCode gratuito

No cambiar:

```text
shell: ask
```

a:

```text
shell: deny
```

La configuración `deny` rompe el tier gratuito utilizado por el proyecto.

---

## 4.6 Actividad de OpenCode

No cambiar arbitrariamente la prioridad de:

```text
reasoning
text
tool
```

ni la interpretación de:

```text
idle
```

El mensaje `idle` final determina que el turno terminó.

---

## 4.7 Aplicación en ejecución

Antes de modificar el código:

1. comprobar si `amiguito.py` está ejecutándose;
2. si está abierto, asumir que el proceso tiene código antiguo cargado;
3. reiniciarlo para comprobar cambios reales.

---

# 5. Cambio arquitectónico principal: separar personaje y panel

Esta decisión debe tomarse **antes de desarrollar el sistema de movimiento**.

Actualmente el personaje vive dentro de la misma ventana que el chat.

Eso impide implementar correctamente:

```text
caminar
sentarse
recorrer bordes
esconderse
aparecer
seguir el cursor
mirar una ventana
```

porque mover el personaje implicaría mover también todo el panel.

## 5.1 Arquitectura

Separar:

```text
Application
│
├── PetWindow
│   └── personaje
│
└── CompanionWindow
    ├── cabecera
    ├── estado
    ├── chat
    ├── input
    └── controles
```

## 5.2 PetWindow

Debe ser una ventana independiente.

Responsabilidades:

* dibujar el personaje;
* animarlo;
* desplazarse;
* recibir clics;
* mostrar pequeñas expresiones;
* permanecer independiente del panel.

No debe contener:

* chat;
* historial;
* OpenCode;
* permisos;
* lógica de conversación.

## 5.3 CompanionWindow

Mantiene la interfaz actual:

* estado;
* conversación;
* entrada;
* chips;
* controles.

Abrir el panel no debe mover necesariamente el personaje.

## 5.4 Interacción

Estado normal:

```text
PetWindow visible
CompanionWindow oculta
```

Click sobre Amiguito:

```text
PetWindow
    ↓
CompanionWindow.show()
```

El personaje puede:

```text
seguir visible
```

o:

```text
integrarse visualmente con el panel
```

pero esto debe decidirse en implementación sin acoplar ambas ventanas.

## 5.5 Criterio de aceptación

Debe ser posible:

1. mover el personaje por la pantalla;
2. mantener el panel estático;
3. abrir el panel haciendo clic en el personaje;
4. cerrar el panel sin perder la posición del personaje;
5. animar el personaje mientras el panel está cerrado.

---

# 6. Fuentes reales de señales

No implementar el Director hasta disponer de señales reales.

Las primeras señales pueden obtenerse sin introducir infraestructura compleja.

---

## 6.1 Inactividad del usuario

### Fuente

API de Windows:

```text
GetLastInputInfo
```

### Datos

Tiempo desde la última entrada de:

* teclado;
* ratón.

### Señales

```text
UserIdle
UserActive
```

### Ejemplo

```text
0–60 s
ACTIVE

60 s+
IDLE
```

El umbral será configurable.

### Regla

No producir eventos repetidos mientras el usuario siga en el mismo estado.

Incorrecto:

```text
UserIdle
UserIdle
UserIdle
UserIdle
...
```

Correcto:

```text
UserIdle
```

una sola vez al cruzar el umbral.

---

# 7. Ventana activa

La implementación ya dispone de:

```text
active_window_title()
foreground_pid()
```

Estas funciones deben convertirse en una fuente estructurada de contexto.

## 7.1 Categorías

Inicialmente:

```text
IDE
BROWSER
TERMINAL
GAME
DISCORD
VIDEO
DOCUMENT
FILE_MANAGER
AMIGUITO
UNKNOWN
```

No intentar detectar todas las aplicaciones del mundo.

## 7.2 Señal

```text
WindowChanged
```

Contenido mínimo:

```json
{
  "title": "...",
  "pid": 1234,
  "category": "IDE"
}
```

## 7.3 Regla

El título de la ventana no debe enviarse automáticamente a OpenCode.

Primero debe convertirse en contexto estructurado.

---

# 8. Archivo activo

La implementación ya dispone de:

```text
FileIndex
guess_file_from_title()
```

Utilizar estas piezas antes de construir un watcher externo.

## Señal

```text
FileChanged
```

Ejemplo:

```json
{
  "path": "src/player.py",
  "project": "mi-proyecto"
}
```

## Limitación actual

Los archivos nuevos no aparecen automáticamente en `FileIndex`.

La primera solución no debe introducir `watchdog`.

Puede utilizarse inicialmente:

```text
polling ligero
```

o:

```text
reconstrucción incremental
```

cuando existan razones suficientes.

---

# 9. Git

No existe actualmente integración Git.

Debe añadirse como fuente separada.

## Primera versión

Usar:

```text
git status --short
```

mediante subprocess.

Solo leer.

No hacer:

```text
git add
git commit
git reset
git checkout
push
```

automáticamente.

## Señales

```text
GitChanged
```

con información como:

```json
{
  "branch": "main",
  "dirty": true,
  "changed_files": 4
}
```

## Frecuencia

No ejecutar Git continuamente a alta frecuencia.

Inicialmente:

```text
polling de baja frecuencia
```

y solo para el proyecto activo.

---

# 10. Actividad de OpenCode

`activity_of()` ya interpreta:

```text
reasoning
text
tool
```

y puede describir:

```text
leyendo
editando
buscando
ejecutando
listando
abriendo web
delegando
pensando
redactando
```

Esto ya constituye una fuente de eventos.

## Eventos

```text
OpenCodeStarted
OpenCodeActivity
OpenCodeFinished
OpenCodeFailed
```

## Ejemplo

```json
{
  "kind": "OpenCodeActivity",
  "activity": "editing",
  "path": "index.html"
}
```

No crear un nuevo sistema de interpretación si `activity_of()` ya proporciona la información necesaria.

---

# 11. Resultado de un turno

El `idle` de OpenCode proporciona una señal especialmente importante.

```text
idle.outcome == succeeded
```

→ éxito.

```text
idle.outcome != succeeded
```

→ fallo.

## Eventos

```text
TaskCompleted
TaskFailed
```

Estos eventos son más útiles para el Director que analizar continuamente texto generado.

---

# 12. Permisos

Los permisos pendientes ya existen.

El estado:

```text
/api/session/{id}/permission
```

puede producir:

```text
PermissionRequested
```

Este evento tiene prioridad sobre muchas acciones autónomas.

---

# 13. Temporizador

El sistema debe poder producir:

```text
TimerElapsed
```

sin depender de OpenCode.

Ejemplos:

```text
han pasado 25 minutos
han pasado 60 minutos
lleva demasiado tiempo sin actividad
```

No utilizar temporizadores para enviar mensajes automáticamente por defecto.

El temporizador genera contexto.

El Director decide.

---

# 14. Mensajes del usuario

Cada mensaje enviado desde Amiguito produce:

```text
UserMessage
```

Con:

```json
{
  "timestamp": "...",
  "text_length": 120,
  "has_file": true,
  "has_selection": false
}
```

No es necesario almacenar siempre el texto completo en eventos.

---

# 15. Matriz de señales

| Señal           | Fuente               |    Coste | Evento                |
| --------------- | -------------------- | -------: | --------------------- |
| Entrada usuario | `GetLastInputInfo`   | muy bajo | `UserActive`          |
| Inactividad     | `GetLastInputInfo`   | muy bajo | `UserIdle`            |
| Ventana         | Win32 actual         |     bajo | `WindowChanged`       |
| Archivo         | `FileIndex` + título |     bajo | `FileChanged`         |
| Cursor          | `GetCursorPos`       | muy bajo | `CursorMoved`         |
| Git             | subprocess           |    medio | `GitChanged`          |
| OpenCode        | API existente        |    medio | `OpenCodeActivity`    |
| Fin turno       | API existente        |     bajo | `TaskCompleted`       |
| Fallo turno     | API existente        |     bajo | `TaskFailed`          |
| Permiso         | API existente        |     bajo | `PermissionRequested` |
| Usuario habla   | UI                   |   mínimo | `UserMessage`         |
| Tiempo          | reloj local          |   mínimo | `TimerElapsed`        |

---

# 16. EventBus

No introducir EventBus como primera pieza de infraestructura.

Primero deben existir consumidores reales.

Inicialmente:

```text
signal source
    ↓
direct consumer
```

Cuando varias partes necesiten la misma señal:

```text
signal source
    ↓
EventBus
    ├── Director
    ├── Memory
    ├── Mood
    ├── Diary
    └── UI
```

## Motivo

Evitar construir una arquitectura de eventos enorme antes de saber qué eventos necesita realmente el sistema.

---

# 17. Niveles de inteligencia

Amiguito tendrá tres niveles.

---

## Nivel 0 — comportamiento local

No necesita IA.

Ejemplos:

* parpadear;
* mirar;
* caminar;
* sentarse;
* dormir;
* seguir cursor;
* cambiar expresión;
* reaccionar a clic;
* esconderse;
* aparecer.

Debe ser barato y determinista.

---

## Nivel 1 — heurísticas

No necesita OpenCode.

Ejemplos:

```text
usuario lleva mucho tiempo trabajando
usuario acaba de volver
ha terminado una tarea
la tarea ha fallado
cambió de proyecto
está mirando otra aplicación
lleva mucho tiempo sin interacción
```

Las heurísticas deben producir:

```text
contexto
```

no necesariamente diálogo.

---

## Nivel 2 — OpenCode

Solo utilizarlo cuando una decisión requiera interpretación.

Ejemplos:

```text
¿este fallo parece relevante?
¿hay algo que merezca comentar?
¿qué tipo de ayuda tendría sentido?
¿la actividad reciente forma parte de una tarea?
```

OpenCode **no debe ejecutarse por cada evento**.

---

# 18. El cerebro lento: sesión separada

Esta decisión es obligatoria.

El Director autónomo no debe compartir la sesión conversacional principal.

Arquitectura:

```text
                    OpenCode
                       │
          ┌────────────┴────────────┐
          │                         │
          ▼                         ▼
 sesión usuario              sesión Director
          │                         │
          ▼                         ▼
 conversación              razonamiento autónomo
```

## Motivo

Un:

```text
POST /prompt
```

modifica la sesión.

Una evaluación autónoma nunca debe contaminar la conversación real del usuario.

---

# 19. Presupuesto de razonamiento autónomo

El Director debe tener límites explícitos.

Valores iniciales recomendados:

```text
AUTONOMOUS_REASONING_ENABLED = true

AUTONOMOUS_REASONING_COOLDOWN = 5 minutos

MAX_AUTONOMOUS_REASONING_PER_HOUR = 6

DISABLE_WHILE_USER_TURN = true

DISABLE_WHILE_PERMISSION_PENDING = true
```

Estos valores son configuración, no constantes conceptuales.

---

# 20. Presupuesto de interrupciones

El sistema debe poder demostrar que no molesta.

Valores iniciales:

```text
MAX_SPONTANEOUS_MESSAGES_PER_HOUR = 3

SPONTANEOUS_MESSAGE_COOLDOWN = 20 minutos

MAX_CONSECUTIVE_SPONTANEOUS_MESSAGES = 1
```

Además:

```text
quiet_hours = configurable
```

Durante horas silenciosas:

```text
no mensajes espontáneos
```

Las animaciones locales sí pueden continuar.

---

# 21. Prioridad de interrupciones

No todas las señales tienen el mismo peso.

Ejemplo conceptual:

```text
PRIORIDAD MUY BAJA
    TimerElapsed
    UserIdle
    WindowChanged

PRIORIDAD BAJA
    GitChanged
    FileChanged

PRIORIDAD MEDIA
    TaskCompleted
    TaskFailed

PRIORIDAD ALTA
    PermissionRequested
    acción explícita del usuario
```

Una prioridad alta no significa necesariamente hablar.

Significa que el evento puede saltarse determinados filtros.

---

# 22. El Director

El `CompanionDirector` es el componente que decide qué hacer.

No controla directamente:

* Tkinter;
* Pillow;
* subprocess;
* OpenCode API;
* Git.

Recibe contexto y devuelve una decisión.

---

# 23. Estados del Director

Estados iniciales:

```text
IDLE
OBSERVING
THINKING
SPEAKING
HELPING
WAITING_USER
FOCUS
SLEEPING
```

No crear decenas de estados hasta que sean necesarios.

---

# 24. Decisiones estructuradas

El Director debe producir decisiones estructuradas.

Ejemplo:

```json
{
  "action": "none"
}
```

o:

```json
{
  "action": "speak",
  "text": "El cambio de index.html no ha terminado bien.",
  "animation": "concerned",
  "priority": "low"
}
```

o:

```json
{
  "action": "animate",
  "animation": "happy"
}
```

o:

```json
{
  "action": "offer_help",
  "reason": "repeated_build_failures"
}
```

---

# 25. `none` es una decisión válida

Debe ser una de las decisiones más frecuentes.

Ejemplo:

```json
{
  "action": "none",
  "reason": "user_is_focused"
}
```

No es necesario mostrar `reason` al usuario.

Sirve para diagnóstico y tests.

---

# 26. El Director no puede inventar contexto

No puede decir:

```text
"Veo que llevas horas luchando con esto."
```

si no existe información que lo demuestre.

No puede asumir:

* estado emocional;
* intención;
* tarea actual;
* frustración;
* cansancio.

Puede utilizar señales observables:

```text
5 fallos consecutivos
archivo X editado
20 minutos de actividad
ventana IDE activa
```

---

# 27. Sistema de permisos autónomos

Separar claramente:

```text
OBSERVE
ACT
ASK
```

---

## OBSERVE

Permitido automáticamente.

Ejemplos:

* leer título de ventana;
* leer posición del cursor;
* detectar inactividad;
* leer Git status;
* leer actividad ya disponible de OpenCode.

---

## ACT

Permitido automáticamente solo dentro de una lista explícita de acciones seguras.

Ejemplos:

* mover personaje;
* cambiar animación;
* mostrar panel;
* escribir una nota local de memoria permitida;
* iniciar un temporizador.

---

## ASK

Nunca debe provocar silenciosamente un cuadro de permiso.

Si una decisión necesita:

```text
edit
shell
webfetch
external_directory
```

el Director debe detenerse.

Debe hacer:

```text
Director
   ↓
mensaje al usuario
   ↓
esperar respuesta
   ↓
confirmación
   ↓
acción
```

---

# 28. Regla crítica de permisos

> **Una evaluación autónoma nunca puede generar directamente una operación que provoque un cuadro de permisos inesperado.**

Esto es obligatorio para preservar el principio:

```text
presencia, no interrupción
```

---

# 29. Context Manager

Crear un `ContextManager`.

No debe almacenar indiscriminadamente todo.

Debe producir un contexto compacto.

Ejemplo:

```json
{
  "time": "morning",
  "user_activity": "active",
  "active_window": {
    "category": "IDE",
    "title": "amiguito.py"
  },
  "active_file": "amiguito.py",
  "project": "mi-amiguito",
  "git": {
    "dirty": true,
    "branch": "main"
  },
  "opencode": {
    "busy": false
  },
  "recent_events": [
    "FileChanged",
    "TaskFailed"
  ]
}
```

---

# 30. Niveles de contexto

No mandar siempre toda la información.

## Minimal

Para heurísticas:

```text
active/idle
window category
busy
```

## Normal

Para Director:

```text
ventana
archivo
proyecto
actividad reciente
Git
tiempo
estado de OpenCode
```

## Deep

Solo cuando OpenCode necesita analizar una situación.

Puede incluir:

* mensajes relevantes;
* fragmentos de archivos;
* historial de eventos;
* errores;
* cambios Git.

---

# 31. Privacidad del contexto

El sistema debe mostrar y controlar qué información se entrega.

Especialmente:

```text
.env
.env.*
credenciales
tokens
secretos
```

Nunca enviar estos archivos automáticamente.

El contexto debe ser configurable por:

```text
carpeta
extensión
archivo
proyecto
```

---

# 32. Transparencia

Cuando corresponda, el usuario debe poder saber:

```text
modelo
archivos adjuntos
número de líneas
tamaño aproximado de contexto
```

Ejemplo:

```text
OpenCode · 1 archivo · 240 líneas
```

No hace falta mostrarlo en cada mensaje.

Debe estar disponible cuando el contexto sea relevante.

---

# 33. Memoria

Separar la memoria del estado técnico.

Actualmente:

```text
state.json
```

contiene estado de aplicación.

En el futuro:

```text
state.json
```

debe mantener:

* sesión;
* geometría;
* configuración;
* estado técnico.

Y:

```text
memory/
```

debe contener información del compañero.

Propuesta:

```text
memory/
├── preferences.json
├── projects.json
├── routines.json
├── recent.json
└── milestones.json
```

---

# 34. Memoria selectiva

No guardar toda la conversación.

La memoria debe contener información reutilizable.

Ejemplos:

```text
preferencia
proyecto habitual
objetivo
rutina
hito
decisión persistente
```

No:

```text
cada frase
cada evento
cada movimiento
```

---

# 35. Memoria episódica

Puede almacenar episodios relevantes:

```json
{
  "timestamp": "...",
  "project": "mi-amiguito",
  "event": "task_completed",
  "summary": "Se separó la ventana del personaje del panel."
}
```

Debe tener límites.

---

# 36. Memoria semántica

Debe almacenar hechos consolidados.

Ejemplo:

```json
{
  "project": "mi-amiguito",
  "fact": "La ventana del personaje es independiente del panel."
}
```

No guardar como memoria semántica algo que solo ocurrió una vez si no tiene valor futuro.

---

# 37. Estado emocional interno

Amiguito puede tener estado interno.

Estados iniciales:

```text
calm
curious
happy
concerned
sleepy
excited
supportive
```

Esto es **estado del personaje**, no diagnóstico del usuario.

No debe afirmar:

```text
"estás deprimido"
"estás frustrado"
"estás cansado"
```

basándose únicamente en señales.

Puede reaccionar a hechos observables:

```text
TaskFailed
```

con:

```text
concerned
```

sin atribuir una emoción al usuario.

---

# 38. Mood y señales

El estado puede depender de:

```text
actividad reciente
éxitos
fallos
tiempo
interacciones
contexto
```

Pero el sistema debe evitar cambios bruscos.

No:

```text
fallo
→ triste inmediatamente
```

ni:

```text
éxito
→ hiperactivo
```

El mood es una capa visual/personaje.

No debe controlar toda la lógica.

---

# 39. Sistema de ánimo y apoyo

Eliminar el patrón:

```text
"¡Tú puedes!"
"Sigue así."
"¡Ánimo!"
"Lo estás haciendo genial."
```

como respuesta genérica.

Una frase espontánea necesita:

```text
evento concreto
+
contexto concreto
+
motivo concreto
```

---

# 40. Regla para frases espontáneas

No debe existir un banco libre de frases positivas que el Director pueda utilizar arbitrariamente.

Una frase debe poder responder:

> ¿Qué evento concreto ha provocado que Amiguito diga esto?

Si la respuesta es:

```text
ninguno
```

la acción debe ser:

```json
{
  "action": "none"
}
```

---

# 41. Ejemplo correcto

Evento:

```text
TaskCompleted
```

Contexto:

```text
proyecto = mi-amiguito
archivo = movement.py
```

Salida posible:

```text
"Ya está: movement.py ha quedado aplicado."
```

No:

```text
"¡Buen trabajo! ¡Sigue así!"
```

---

# 42. Movimiento

Una vez separada `PetWindow`, implementar:

```text
MovementController
```

Responsabilidades:

* posición;
* velocidad;
* destino;
* límites;
* obstáculos básicos;
* transición entre estados.

---

# 43. AnimationController

Separar:

```text
MovementController
```

de:

```text
AnimationController
```

Moverse no determina automáticamente la animación.

Ejemplo:

```text
WALK + curious
WALK + sleepy
IDLE + curious
IDLE + sleepy
```

---

# 44. BehaviourController

Encima:

```text
BehaviourController
```

decide comportamientos.

Inicialmente:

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

No implementar todos inmediatamente.

---

# 45. El escritorio como espacio

Amiguito debe entender la pantalla como zonas.

Ejemplo:

```text
desktop
taskbar
window_edge
corner
widget
```

No es necesario un sistema de visión por ordenador.

Son geometrías y datos de ventanas.

---

# 46. Comportamiento WANDER

Debe poder:

1. seleccionar destino válido;
2. desplazarse;
3. detenerse;
4. cambiar animación;
5. esperar;
6. elegir otro destino.

No caminar continuamente.

Ejemplo:

```text
walk
→ stop
→ look
→ sit
→ walk
```

---

# 47. Cursor

Windows permite obtener posición mediante:

```text
GetCursorPos
```

Primera versión:

```text
CursorMoved
```

No reaccionar a cada pixel.

Usar umbral.

Ejemplo:

```text
si distancia > N píxeles:
    CursorMoved
```

---

# 48. Mirada

El personaje puede mirar hacia:

```text
cursor
ventana activa
dirección de movimiento
centro de pantalla
```

La mirada debe ser local.

No necesita OpenCode.

---

# 49. Focus Mode

Detectar que el usuario está trabajando intensamente.

Señales:

```text
IDE activo
actividad reciente
OpenCode ocupado
poca interacción con Amiguito
```

En `FOCUS`:

* reducir movimiento;
* reducir mensajes;
* evitar llamadas autónomas;
* priorizar reacciones visuales pequeñas.

---

# 50. Tareas

Crear posteriormente:

```text
TaskManager
```

Debe gestionar tareas explícitas.

Ejemplo:

```text
Implementar movimiento
├── separar PetWindow
├── añadir movimiento
└── probar DPI
```

No inventar tareas importantes.

---

# 51. Recordatorios

Los recordatorios deben ser explícitos.

Amiguito puede decir:

```text
"Me dijiste que querías revisar esto a las 18:00."
```

pero no:

```text
"Creo que deberías descansar."
```

sin una razón o configuración que lo justifique.

---

# 52. Git

Segunda fase de Git:

```text
branch
dirty
changed files
last commit
```

Tercera fase, si se desea:

```text
review
commit
```

Pero las operaciones que modifican Git requieren confirmación.

Nunca:

```text
git reset
git clean
git push
```

automáticamente.

---

# 53. Diario de trabajo

Crear posteriormente:

```text
WorkDiary
```

Puede registrar eventos relevantes:

```text
09:32 comenzó trabajo
09:45 editó movement.py
10:02 compilación correcta
10:10 tarea completada
```

Debe resumir, no registrar cada frame.

---

# 54. Preguntas futuras

Con el diario:

```text
¿Qué hice esta mañana?
```

puede producirse:

```text
- Trabajaste en Amiguito.
- Separaste el sistema de ventanas.
- Modificaste movement.py.
- Hubo dos fallos de compilación.
- Terminaste con una compilación correcta.
```

No inventar eventos ausentes.

---

# 55. Arquitectura de módulos

El fichero actual de ~1.679 líneas debe dividirse progresivamente.

Objetivo:

```text
mi-amiguito/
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
│   ├── input.py
│   ├── clipboard.py
│   └── git.py
│
├── tests/
│   ├── fakes/
│   ├── test_activity.py
│   ├── test_bridge.py
│   ├── test_context.py
│   ├── test_memory.py
│   ├── test_pet.py
│   ├── test_permissions.py
│   ├── test_state.py
│   └── test_ui.py
│
└── memory/
```

No hacer el refactor completo de golpe.

---

# 56. Estrategia de refactor

Regla:

> **Extraer sin cambiar comportamiento.**

Orden:

```text
state
↓
OpenCode
↓
activity
↓
system/context
↓
Pet
↓
UI
↓
Application
```

Después de cada extracción:

```text
py_compile
tests
arranque real
```

---

# 57. Tests

Las pruebas temporales deben entrar en el proyecto.

No depender permanentemente del scratchpad.

Estructura:

```text
tests/
├── fakes/
│   ├── opencode.py
│   ├── windows.py
│   └── clock.py
│
├── test_activity.py
├── test_bridge.py
├── test_context.py
├── test_memory.py
├── test_pet.py
├── test_permissions.py
├── test_state.py
└── test_ui.py
```

---

# 58. Fake OpenCode

El test no debe depender de:

```text
OpenCode Desktop
```

para verificar:

* timeline;
* respuestas;
* errores;
* permisos;
* `idle`;
* actividad.

Debe existir:

```text
FakeOpenCode
```

que reproduzca el contrato necesario.

---

# 59. Fake Windows

Para pruebas:

```text
FakeWindowProvider
```

debe poder devolver:

```text
active title
pid
category
```

sin depender de ventanas reales.

---

# 60. Fake Clock

Para probar:

```text
cooldowns
quiet hours
idle
timers
```

utilizar un reloj controlable.

Ejemplo conceptual:

```text
clock.advance(20 minutes)
```

Así no hay que esperar realmente 20 minutos.

---

# 61. Pruebas mínimas de Director

Debe probarse:

```text
usuario activo
→ none
```

```text
usuario en foco
→ none
```

```text
turno OpenCode activo
→ none
```

```text
cooldown activo
→ none
```

```text
evento relevante
→ posible decisión
```

```text
acción necesita permiso
→ no ejecutar
```

---

# 62. Criterio de aceptación de la Fase 1

Debe cumplirse:

```text
python -m py_compile ...
```

y:

```text
test_reports
test_shot
```

en verde.

Además:

* la aplicación real arranca;
* no aparece `PERSONA` como mensaje del usuario;
* `choose_project()` limpia correctamente el estado;
* los no-op tienen feedback;
* archivos nuevos pueden detectarse;
* avisos tienen contraste suficiente;
* no se rompe DPI;
* no se rompe `Pet.signature()`;
* no aparecen ventanas de consola;
* no hay Tk desde workers.

---

# 63. Fase 1 — Estabilidad

Implementar:

1. Tests dentro del proyecto.
2. `fakes/`.
3. Corregir `PERSONA`.
4. Corregir orden de persistencia de `choose_project`.
5. Feedback de:

   * input vacío;
   * busy;
   * nueva charla durante busy.
6. Mejorar contraste.
7. Índice incremental o actualización ligera.
8. Reintentos de red básicos.
9. Eliminar `WATCH()` si se confirma que está muerto.
10. Separar configuración UI donde corresponda.

### No hacer

Todavía:

* memoria;
* Director;
* mood;
* llamadas autónomas;
* Git de escritura;
* tareas;
* comportamiento complejo.

---

# 64. Fase 1.5 — Ventana partida

Objetivo:

```text
PetWindow
+
CompanionWindow
```

Criterios:

* personaje independiente;
* movimiento independiente;
* panel independiente;
* click abre panel;
* posición persistente;
* DPI correcto;
* animación 60 fps;
* modo pastilla funcional.

### No hacer

Todavía:

* navegación autónoma compleja;
* EventBus completo;
* OpenCode autónomo.

---

# 65. Fase 2 — Presencia

Implementar:

* `MovementController`;
* `AnimationController`;
* `BehaviourController`;
* WANDER;
* SIT;
* SLEEP;
* LOOK;
* FOLLOW_CURSOR;
* zonas de pantalla;
* multi-monitor básico.

Criterio:

> Amiguito puede existir visualmente en el escritorio sin necesitar OpenCode.

---

# 66. Fase 2.1 — Señales

Implementar:

* `GetLastInputInfo`;
* `GetCursorPos`;
* ventana activa;
* categoría de ventana;
* archivo activo;
* Git read-only;
* temporizadores;
* actividad de OpenCode.

Criterio:

> El sistema puede producir señales útiles sin utilizar un LLM.

---

# 67. Fase 3 — Director heurístico

Crear:

```text
CompanionDirector
```

Primero sin OpenCode.

Ejemplos:

```text
TaskFailed
+
usuario activo
+
no cooldown
→
possible_support
```

```text
IDE active
+
OpenCode busy
→
FOCUS
```

```text
UserIdle
+
sin tarea pendiente
→
none
```

Criterio:

> El Director puede decidir acciones sencillas sin consumir OpenCode.

---

# 68. Fase 3.1 — OpenCode Director

Crear:

```text
DirectorSession
```

independiente de la sesión del usuario.

Enviar únicamente contexto estructurado.

El resultado debe ser JSON validable.

Ejemplo:

```json
{
  "action": "none"
}
```

Si la respuesta no es válida:

```text
fallback → none
```

Nunca ejecutar acciones peligrosas por JSON mal formado.

---

# 69. Fase 3.2 — Presupuesto

Implementar y testear:

```text
reasoning cooldown
message cooldown
hourly limit
quiet hours
busy suppression
permission suppression
```

Criterio:

> Es imposible que una mala decisión aislada produzca una cascada de llamadas o mensajes.

---

# 70. Fase 4 — Memoria

Implementar:

```text
preferences
projects
routines
recent
milestones
```

Después:

```text
episodic memory
semantic memory
```

Criterio:

> La memoria aporta continuidad sin convertirse en un volcado de todas las conversaciones.

---

# 71. Fase 5 — Productividad

Añadir:

* TaskManager;
* subtareas;
* recordatorios;
* Git;
* Focus Mode;
* WorkDiary;
* resúmenes.

Criterio:

> Amiguito puede ayudar a organizar trabajo real sin tomar decisiones destructivas por su cuenta.

---

# 72. Fase 6 — Personalidad

Solo después de que todo lo anterior sea estable:

* mood;
* expresiones;
* humor;
* espontaneidad;
* voz;
* lenguaje;
* pequeñas rutinas;
* comportamiento contextual.

La personalidad debe apoyarse en el sistema real.

No utilizar personalidad como sustituto de inteligencia.

---

# 73. Multi-monitor y DPI

Actualmente `SCALE` se calcula al arrancar.

La implementación futura debe contemplar:

```text
monitor A → 150 %
monitor B → 100 %
```

La ventana debe recalcular su escala al cambiar de monitor.

No utilizar:

```text
tk scaling
```

como solución.

Debe utilizarse la información DPI de Windows y mantener la abstracción:

```text
S()
```

---

# 74. Rendimiento

Objetivos:

```text
60 fps
```

cuando el personaje está visible y activo.

Cuando no sea necesario:

```text
reducir trabajo
```

No degradar primero sin medir.

La optimización existente:

```text
Pet.signature()
```

debe mantenerse.

---

# 75. Modo oculto/pastilla

Cuando Amiguito esté oculto:

```text
no renderizar animación completa
```

La aplicación puede mantener:

* hotkey;
* estado;
* timers mínimos.

Al restaurar:

```text
reanudar animación
```

---

# 76. Red y OpenCode

`Bridge.call()` necesita distinguir al menos:

```text
Desktop cerrado
timeout
provider error
FreeTierError
sesión inválida
error HTTP
```

No convertir todos en:

```text
offline
```

---

# 77. Reintentos

Añadir:

```text
retry
backoff
```

solo para errores que puedan recuperarse.

No reintentar automáticamente:

```text
provider.auth
permission rejection
invalid request
```

Ejemplo:

```text
1er intento
↓
250 ms
↓
2º intento
↓
750 ms
↓
3º intento
```

Los valores reales deben ser configurables.

---

# 78. Markdown

La limpieza actual:

```text
plain_md()
```

es suficiente para la primera versión.

Posteriormente puede distinguir:

```text
texto
código
lista
acción
resultado
```

Pero no introducir un renderer complejo hasta que exista una necesidad real.

---

# 79. Transparencia del contexto

Cuando el usuario envía:

```text
archivo
```

debe quedar claro:

```text
qué archivo
cuántas líneas
si fue recortado
```

Ejemplo:

```text
adjuntado: amiguito.py · 400 líneas · recortado
```

---

# 80. No-op de interfaz

Los no-op actuales:

```text
campo vacío
busy
nueva charla mientras busy
```

deben proporcionar feedback mínimo.

Ejemplo:

```text
no puedo enviar todavía: sigo trabajando
```

No convertir esto en mensajes de chat normales.

Puede ser:

```text
status
notice
tooltip
```

---

# 81. Accesibilidad

Revisar:

* contraste;
* foco;
* tamaño;
* legibilidad;
* interacción de teclado.

No bloquear el roadmap por soporte completo de lectores de pantalla en primera instancia.

---

# 82. Internacionalización

Los textos UI deben dejar de estar dispersos.

Propuesta:

```text
i18n/
├── es.json
└── en.json
```

No implementar varios idiomas antes de separar los textos.

---

# 83. Registro

Mantener:

```text
amiguito.log
```

pero evitar registrar:

* contenido completo de archivos;
* credenciales;
* conversaciones privadas innecesarias.

Registrar:

```text
evento
timestamp
duración
resultado
error
```

---

# 84. Observabilidad del Director

Debe existir un modo de diagnóstico.

Ejemplo:

```text
Director:
  evento = TaskFailed
  cooldown = false
  focus = true
  decision = none
  reason = user_is_focused
```

Esto permitirá saber por qué Amiguito no habló.

---

# 85. Modo debug

Debe poder activarse sin modificar código.

Ejemplo:

```text
AMIGUITO_DEBUG=1
```

o configuración equivalente.

Mostrar:

```text
FPS
estado
evento actual
Director
cooldown
OpenCode
```

solo en modo debug.

---

# 86. Seguridad

El sistema debe aplicar el principio:

```text
least privilege
```

Por defecto:

```text
observar → sí
hablar → limitado
actuar localmente → limitado
modificar archivos → no
ejecutar comandos → no
acceso externo → no
```

hasta recibir consentimiento.

---

# 87. Acciones destructivas

Nunca autónomas:

```text
delete
reset
clean
push
install
uninstall
kill process
change system settings
```

Una futura lista de acciones permitidas debe ser explícita.

---

# 88. OpenCode como razonador, no como sistema operativo

OpenCode puede:

```text
interpretar
resumir
analizar
proponer
decidir
```

Pero Amiguito debe controlar:

```text
qué información recibe
qué acciones puede solicitar
qué permisos tiene
cuándo se llama
cuándo se ignora
```

No convertir OpenCode en un proceso omnipotente.

---

# 89. Regla de coste

Antes de llamar a OpenCode preguntar:

```text
¿esto puede resolverse localmente?
```

Si sí:

```text
no llamar
```

Si una heurística es suficiente:

```text
no llamar
```

Solo si hace falta interpretación:

```text
llamar
```

---

# 90. Ejemplo completo

Situación:

```text
usuario está programando
```

Señales:

```text
WindowChanged → IDE
FileChanged → player.py
UserActive
```

No llamar a OpenCode.

Amiguito:

```text
WATCH_CODE
```

---

Después:

```text
OpenCode
→ TaskFailed
```

Director local evalúa:

```text
usuario activo
cooldown terminado
fallo real
```

Puede decidir:

```text
candidate = offer_help
```

Si la decisión es sencilla:

```text
no OpenCode
```

Si necesita interpretación:

```text
DirectorSession
```

recibe:

```json
{
  "event": "TaskFailed",
  "file": "player.py",
  "project": "example",
  "recent_activity": [
    "edit",
    "bash",
    "idle: failed"
  ],
  "user_state": "active",
  "focus": true
}
```

Puede devolver:

```json
{
  "action": "none"
}
```

y Amiguito no habla.

O:

```json
{
  "action": "offer_help",
  "text": "El último intento con player.py ha fallado. Si quieres, puedo mirar el resultado."
}
```

Entonces:

```text
Amiguito habla
```

sin ejecutar ninguna acción peligrosa.

---

# 91. Ejemplo de acción que NO debe ocurrir

Evento:

```text
TaskFailed
```

Director decide:

```text
"Voy a arreglarlo."
```

y llama:

```text
edit
```

Resultado:

```text
cuadro de permisos
```

Esto está prohibido.

Debe ser:

```text
TaskFailed
↓
Director
↓
offer_help
↓
usuario confirma
↓
acción
```

---

# 92. Ejemplo de exceso de autonomía

Incorrecto:

```text
usuario está idle
↓
OpenCode
↓
"Creo que necesita motivación"
↓
mensaje
```

Correcto:

```text
UserIdle
↓
heurística
↓
no hay evento relevante
↓
none
```

---

# 93. Ejemplo de memoria

Incorrecto:

```text
cada FileChanged
↓
guardar
```

Correcto:

```text
TaskCompleted
↓
resumen relevante
↓
evaluar si merece memoria
↓
guardar si aporta continuidad
```

---

# 94. Ejemplo de personalidad

Incorrecto:

```text
cada 20 minutos
→ "¡Ánimo!"
```

Correcto:

```text
evento concreto
+
contexto
+
cooldown
+
momento apropiado
→ mensaje contextual
```

---

# 95. Principio de no repetición

Amiguito no debe repetir:

```text
la misma frase
```

ni:

```text
la misma reacción
```

a intervalos cortos.

Guardar historial suficiente para detectar:

```text
última acción
último mensaje
último evento comentado
```

---

# 96. Principio de estabilidad

Una nueva característica no debe entrar en el proyecto hasta que:

```text
pueda fallar de forma segura
```

Ejemplo:

Si OpenCode está caído:

```text
Director → fallback local
```

No:

```text
todo Amiguito deja de funcionar
```

---

# 97. Fallbacks

### OpenCode caído

```text
comportamiento local sigue funcionando
```

### Git falla

```text
contexto Git = unknown
```

### detección de ventana falla

```text
category = UNKNOWN
```

### memoria corrupta

```text
usar defaults
```

### decisión JSON inválida

```text
none
```

### Director tarda demasiado

```text
cancelar/ignorar
```

---

# 98. Tiempo máximo del Director

El razonamiento autónomo no debe bloquear la aplicación.

Debe tener timeout independiente.

Si tarda demasiado:

```text
cancelar evaluación
→ none
```

El personaje sigue funcionando.

---

# 99. No depender del Director para animación

Esto es importante.

Nunca:

```text
esperar OpenCode
↓
animar
```

Debe ser:

```text
animación local
+
Director opcional
```

La personalidad no puede degradar el rendimiento.

---

# 100. Arquitectura final

```text
                         ┌─────────────────────┐
                         │       Windows       │
                         │ input / windows /   │
                         │ cursor / filesystem │
                         └──────────┬──────────┘
                                    │
                                    ▼
                         ┌─────────────────────┐
                         │   Signal Sources    │
                         └──────────┬──────────┘
                                    │
                                    ▼
                         ┌─────────────────────┐
                         │      Context        │
                         └──────────┬──────────┘
                                    │
                          ┌─────────┴─────────┐
                          │                   │
                          ▼                   ▼
                   heurísticas          CompanionDirector
                          │                   │
                          │            ┌──────┴──────┐
                          │            │             │
                          │            ▼             ▼
                          │        none/local   OpenCode
                          │                          │
                          │                          ▼
                          │                    structured decision
                          │                          │
                          └──────────────┬───────────┘
                                         │
                                         ▼
                              ┌────────────────────┐
                              │ BehaviourController│
                              └─────────┬──────────┘
                                        │
                              ┌─────────┴─────────┐
                              ▼                   ▼
                       AnimationController  MovementController
                              │                   │
                              └─────────┬─────────┘
                                        ▼
                                   PetWindow

                       CompanionWindow
                              │
                              ├── Chat
                              ├── Input
                              ├── Status
                              ├── Permissions
                              └── Context
```

---

# 101. Orden definitivo de implementación

No cambiar este orden sin motivo técnico.

```text
FASE 1
Estabilidad + tests + defectos actuales

        ↓

FASE 1.5
Separación PetWindow / CompanionWindow

        ↓

FASE 2
Movimiento + animación + presencia

        ↓

FASE 2.1
Fuentes de señales reales

        ↓

FASE 3
Director heurístico

        ↓

FASE 3.1
Director + OpenCode en sesión independiente

        ↓

FASE 3.2
Presupuestos + permisos + seguridad

        ↓

FASE 4
Memoria

        ↓

FASE 5
Productividad

        ↓

FASE 6
Personalidad avanzada
```

---

# 102. Qué NO hacer todavía

No implementar prematuramente:

* agentes múltiples;
* visión por ordenador;
* reconocimiento de emociones;
* voz compleja;
* memoria vectorial;
* base de datos pesada;
* watchers sofisticados;
* planificación autónoma general;
* automatización del sistema operativo;
* ejecución autónoma de comandos;
* sistema de plugins propio;
* rediseño visual completo;
* motor de comportamiento gigantesco.

Primero demostrar el comportamiento básico.

---

# 103. Riesgos principales

## Riesgo 1 — exceso de llamadas a OpenCode

Solución:

```text
heurísticas primero
cooldown
presupuesto
sesión separada
```

---

## Riesgo 2 — interrupciones

Solución:

```text
none por defecto
cooldown
focus mode
quiet hours
límite por hora
```

---

## Riesgo 3 — permisos inesperados

Solución:

```text
OBSERVE / ACT / ASK
```

y:

```text
ASK → usuario
```

---

## Riesgo 4 — arquitectura demasiado abstracta

Solución:

```text
implementar señal real antes de crear abstracción
```

---

## Riesgo 5 — degradar rendimiento

Solución:

```text
Pet.signature()
60 fps
local-first
no OpenCode para animación
```

---

## Riesgo 6 — romper DPI

Solución:

```text
S()
SetProcessDpiAwareness
sin tk scaling
```

---

## Riesgo 7 — contaminar la sesión del usuario

Solución:

```text
DirectorSession independiente
```

---

## Riesgo 8 — personalidad genérica

Solución:

```text
evento concreto
→ contexto
→ decisión
→ frase contextual
```

---

## Riesgo 9 — memoria excesiva

Solución:

```text
memoria selectiva
```

---

## Riesgo 10 — refactor masivo

Solución:

```text
extracción incremental
+
tests después de cada paso
```

---

# 104. Definición de "hecho"

Una fase no está terminada porque:

```text
el código existe
```

Está terminada cuando:

1. compila;
2. las pruebas pasan;
3. la aplicación real arranca;
4. el comportamiento esperado puede demostrarse;
5. los fallos tienen fallback;
6. no viola las reglas de compatibilidad;
7. no introduce interrupciones no autorizadas;
8. no introduce permisos inesperados;
9. el rendimiento sigue dentro del presupuesto;
10. la documentación refleja el comportamiento real.

---

# 105. Checklist de cada cambio

Antes:

```text
[ ] ¿La app está abierta?
[ ] ¿Qué parte existente voy a tocar?
[ ] ¿Hay una prueba que cubra esto?
[ ] ¿Necesito una nueva señal?
[ ] ¿Necesito OpenCode?
```

Durante:

```text
[ ] Tk solo en hilo principal
[ ] DPI mediante S()
[ ] Pet.signature() intacto
[ ] CREATE_NO_WINDOW intacto
[ ] no alterar contrato OpenCode sin comprobarlo
```

Después:

```text
[ ] py_compile
[ ] tests
[ ] aplicación real
[ ] log
[ ] captura si afecta UI
[ ] rendimiento
```

---

# 106. Regla para futuros agentes

Si un agente recibe este documento y quiere implementar una funcionalidad que no está especificada suficientemente:

**no debe inventar una arquitectura completa.**

Debe identificar:

```text
dato faltante
señal faltante
contrato faltante
criterio de aceptación faltante
```

y resolver primero esa pieza.

---

# 107. Reparto técnico de la ventana partida

§5 toma la decisión; esta sección fija el reparto para que no lo invente cada implementador.

## 107.1 Bucle de render

* `_animate` sigue corriendo **una sola vez**, en el hilo Tk principal (§4.2).
* `Pet.render()` escribe en un único lienzo `PetCanvas`, que pasa a vivir dentro de `PetWindow`.
* `CompanionWindow` **no** dibuja el personaje.
* La condición de "no renderizar si está oculto" pasa a depender de `PetWindow` y de la pastilla, no de la raíz.

## 107.2 Propiedad de cada elemento

| Elemento | Ventana |
| --- | --- |
| personaje, su arrastre y sus clics | `PetWindow` |
| cabecera, pie de estado, chat, entrada, chips | `CompanionWindow` |
| diálogos de permiso | `CompanionWindow` |
| pastilla | reemplaza a `PetWindow` |
| hotkey `Ctrl+Shift+A` | alterna pastilla ↔ normal, igual que hoy |

Reglas:

* si al entrar en pastilla el panel estaba abierto, el panel se cierra;
* no puede existir panel visible sin `PetWindow` visible.

## 107.3 Geometría

* `state.json` pasa a `geometry_pet` y `geometry_panel`.
* La clave antigua `geometry` se asigna a `geometry_pet` para no romper instalaciones existentes.
* Al abrir el panel se coloca junto al muñeco (derecha si cabe, si no izquierda, si no debajo) **sin mover el muñeco**.

## 107.4 Orden y clic

* Ambas `overrideredirect(True)` y ambas topmost.
* El panel siempre por encima de `PetWindow` (`lift()` al abrir).
* Clic sobre el muñeco → `CompanionWindow.show()` + `lift()`.

## 107.5 Criterio de aceptación

`test_shot` ampliado a dos ventanas: ambas dentro de pantalla, DPI correcto en cada una, 60 fps con el panel abierto **y** cerrado, pastilla y hotkey funcionando, y `geometry` antigua restaurándose.

---

# 108. Panel oculto y eventos que exigen atención

§5.4 fija "panel oculto" como estado por defecto; eso cambia el producto frente a la versión actual (panel siempre visible). Esta sección hace explícito el nuevo comportamiento.

## 108.1 Apertura automática del panel

Solo se abre cuando ocurre algo que **el usuario inició** y debe resolver:

1. `PermissionRequested` durante un turno suyo → abrir y mostrar el diálogo.
2. `error` / `offline` de un turno suyo → abrir y mostrar la línea de error.

## 108.2 Nunca abre el panel

`WindowChanged`, `GitChanged`, `FileChanged`, `TaskCompleted`, notas del diario, frases espontáneas, movimientos del personaje.

## 108.3 Resto

* Si el usuario cierra el panel con un turno en marcha, siguen aplicándose 108.1 y 108.2.
* El panel nunca se centra encima del editor: se coloca donde indica §107.3.

---

# 109. Destino visual de `speak` y qué cuenta como interrupción

## 109.1 Dónde se pinta

* `action: speak` → **globo de habla sobre `PetWindow`**, máximo 2 líneas (~120 caracteres); si no cabe, se trunca.
* Si el panel está abierto, la misma frase aparece además como burbuja en el chat.
* Si el panel está cerrado, **no** se añade al historial: se registra lo que el usuario llegó a ver.
* Duración: 4-6 s o hasta el siguiente evento.

## 109.2 Qué cuenta como interrupción (para §20)

Cuentan:

* globo o burbuja de frase espontánea → es lo que descuenta `MAX_SPONTANEOUS_MESSAGES_PER_HOUR`;
* apertura automática del panel (§108.1).

No cuentan (son respuesta, no interrupción):

* pie de estado, `notice` y `note` del sistema;
* cualquier cosa pedida explícitamente por el usuario;
* permisos derivados de una acción suya.

## 109.3 Trazabilidad

Cada frase espontánea se registra en el log con `evento=<…> decision=speak reason=<…>` (§84). Si no tiene evento concreto, la decisión es `none` (§40).

---

# 110. Canal de salida del Director

* El Director corre en un hilo secundario y **nunca** toca Tk (§4.2).
* Emite por `self.q` mediante un kind nuevo: `decision`.
* `_pump` consume `decision` y la ejecuta:

| Decisión | Efecto en UI |
| --- | --- |
| `speak` | globo (§109.1) y, si procede, burbuja |
| `animate` | cambia el estado del personaje |
| `offer_help` | nota breve y espera de respuesta |
| `none` | solo traza en log, ninguna UI |

* Si `busy` está activo, la `decision` **se encola y no se muestra** hasta `_end_turn`, salvo prioridad ALTA (§21).
* Toda decisión incluye `reason` para diagnóstico (§84).
* Si el Director no responde en su timeout (§98), la evaluación se descarta y no llega a producir `decision`.

---

# 111. Orden de activación del razonador autónomo

* `AUTONOMOUS_REASONING_ENABLED = false` **por defecto**.
* Pasa a `true` solo cuando la Fase 3.2 (cooldown, límites horarios, quiet hours, supresión por busy y por permiso) esté implementada **y** con tests en verde.
* El orden efectivo es **3.2 → 3.1 → activación**: la Fase 3.1 entrega el código **apagado**.
* La activación es siempre un cambio explícito de configuración (§113); nada la hace sola al arrancar.
* Si salta cualquier presupuesto, vuelve a `false` y se registra el motivo.

---

# 112. Cuota compartida del Tier gratuito

Los turnos del usuario y las evaluaciones del Director consumen **la misma** cuota de proveedor.

* Prioridad absoluta del turno del usuario: si `busy`, el Director no lanza evaluaciones (§19 `DISABLE_WHILE_USER_TURN`).
* Si el usuario envía un mensaje con una evaluación en vuelo, se cancela o se descarta su resultado.
* Detección: `FreeTierError`, HTTP 429 o rate limit → contador de rechazo. Con **2 rechazos en 10 minutos**, `AUTONOMOUS_REASONING_ENABLED = false` durante 30 min, con traza en log.
* Un fallo de cuota **nunca** se reintenta (coherente con §77).
* Métrica diaria en log: `calls_user`, `calls_director`, `rejected_by_quota`.

---

# 113. Superficie de configuración

Los valores de §19, §20 y §111 necesitan dónde vivir.

* Fichero nuevo: `%APPDATA%\amiguito\config.json`, **separado** de `state.json` (técnico) y de `memory/` (compañero).
* Si no existe, se crea con los defaults del código. Si existe incompleto, se rellenan las claves que falten sin borrar las demás. Si es JSON inválido, se ignoran los valores, se usan defaults y se traza (§97).
* Claves mínimas:

```json
{
  "autonomous_reasoning_enabled": false,
  "reasoning_cooldown_s": 300,
  "max_reasoning_per_hour": 6,
  "max_spontaneous_messages_per_hour": 3,
  "spontaneous_cooldown_s": 1200,
  "quiet_hours": [],
  "idle_threshold_s": 60
}
```

* Se lee al arrancar y se vuelve a leer tras reiniciar. En Fases 1-3 **no hay UI de ajustes**: se edita a mano.
* Ninguna clave puede saltarse §4: `shell: deny`, DPI/`tk scaling`, `Pet.signature()` y `CREATE_NO_WINDOW` **no** son configurables.

---

# 114. Ajuste del orden: señales mínimas antes de Fase 2

Problema: §65 (Fase 2) pide `WATCH_CODE` y `LOOK_AT_WINDOW`, pero la categoría de ventana llega en §66 (Fase 2.1), una fase más tarde.

* **Adelantar a Fase 1.5** las dos señales baratas: `GetLastInputInfo` (ACTIVE/IDLE) y categoría de ventana a partir de `foreground_pid()` + título (§7).
* Con eso, Fase 2 puede incluir `WATCH_CODE`, `LOOK_AT_WINDOW`, `FOLLOW_CURSOR` y un FOCUS básico.
* Comportamientos sin dependencia de señales, para empezar por ellos: `WANDER`, `SIT`, `SLEEP`, `CELEBRATE` local.

Criterio cuantitativo de Fase 2 (sustituye al cualitativo de §65):

1. 60 fps medidos con panel abierto y cerrado, andando y quieto.
2. El personaje no sale de la zona válida ni se solapa con la pastilla.
3. 24 h de uso sin aumento notable de memoria ni de CPU en reposo (referencia actual: 7 %).
4. Cada comportamiento demostrable con el modo debug (§85).

---

# 115. Operativa de este documento

* **Fuente única**: este fichero (`IDEAS A APLICAR v2.md`). La versión anterior (`IDEAS A APLICAR.md`) queda **obsoleta** y lleva aviso en su cabecera; si hay conflicto, manda v2.
* `CONTEXTO-AGENTE.md` describe el código **tal como está hoy**. Si se implementa cualquier fase, hay que actualizarlo: no debe convertirse en una especificación viva paralela.
* **Extracto de ejecución** (`EJECUCION.md`, una página): reglas absolutas (§4), orden de fases (§101), definición de "hecho" (§104), checklist (§105) e índice de secciones. Un agente nuevo empieza ahí; este documento se consulta por sección, no se lee entero.
* Toda sección nueva debe responder los ocho puntos de §0 o no debe existir.
* Al añadir o renumerar secciones, actualizar el índice del extracto.

---

# 116. Principio final

Amiguito no debe convertirse en:

```text
un chatbot pegado al escritorio
```

ni en:

```text
un agente autónomo que hace cosas continuamente
```

Debe convertirse en:

```text
un pequeño habitante inteligente del escritorio
```

que:

* observa cuando tiene sentido;
* entiende el contexto sin necesitar un LLM para todo;
* utiliza OpenCode cuando realmente necesita razonamiento;
* recuerda lo importante;
* puede ayudar con trabajo real;
* tiene presencia física mediante movimiento;
* tiene personalidad;
* respeta el foco del usuario;
* pide permiso cuando corresponde;
* no ejecuta acciones peligrosas por su cuenta;
* y, sobre todo, **sabe cuándo quedarse quieto**.

La arquitectura final debe preservar esta jerarquía:

```text
SEGURIDAD
    ↓
ESTABILIDAD
    ↓
NO INTRUSIÓN
    ↓
RENDIMIENTO
    ↓
CONTEXTO
    ↓
INTELIGENCIA
    ↓
PERSONALIDAD
    ↓
EXTRAS
```

La inteligencia no debe utilizarse para justificar una mala experiencia.

La personalidad no debe sustituir al contexto.

OpenCode no debe sustituir a la arquitectura.

Y la autonomía nunca debe sustituir al consentimiento del usuario cuando una acción requiere permiso.

> **El éxito de Amiguito no se mide por cuántas veces habla, sino por cuántas veces podría haber hablado y correctamente decide no hacerlo.**
