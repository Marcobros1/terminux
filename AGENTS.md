# AGENTS.md — reglas de este workspace

## 0. La memoria, primero — siempre

> **Antes de hacer nada en este workspace, lee `Memory.md` (esta misma carpeta) entero.**

1. **Siempre**, sea cual sea la tarea: leer `Memory.md` antes de buscar, editar, ejecutar o
   proponer nada. No sirve con mirar un apartado: léelo completo.
2. **`Memory.md` es memoria continua, no un informe final.** Se actualiza **después de cada
   acción relevante** — decisión tomada, prueba ejecutada, fichero creado, defecto encontrado,
   bloqueo aparecido — y no solo al acabar una fase. Es lo único que sobrevive a una
   **compactación de sesión**: si no lo escribes en ese momento, el contexto se pierde.
3. **Si acabas de despertar de una compactación**, tu primer gesto es leer `Memory.md` entero
   (sección A = estado y siguiente paso, sección C = registro de lo hecho) antes de cualquier
   otra lectura o acción.
4. Si `Memory.md` y el código **discrepan, manda el código**: corrige la memoria.
5. La memoria no sustituye a leer el fichero que vayas a tocar; solo te ahorra descubrir otra
   vez lo que ya se sabe (y te evita repetir errores ya anotados).

## 1. Flujo de trabajo con agentes (worktrees y workers)

Este workspace sigue el flujo de trabajo de **Orca/OpenCode**:

- **Chat principal (`main`)**: es para **decidir, organizar y revisar resultados**. No edita
  código de features. Aquí se aprueban hitos, commits y pushes.
- **Worktree**: una copia aislada del repositorio en una rama de feature. Cada feature vive
  en su propio worktree.
- **Worker**: un agente de desarrollo que trabaja en el worktree de su rama. Tiene su propia
  pestaña de chat, independiente del chat principal.
- **Orquestador (Orca)**: gestiona worktrees, lanza workers y facilita la comunicación.

### Crear worktree (antes de lanzar un worker)

```bash
orca worktree create --repo <repo> --name <nombre> --branch <rama>
```

Ejemplo:
```bash
orca worktree create --repo Marcobros1/terminux --name h1-observador --branch feat/h1-observador
```

Esto crea una carpeta `<nombre>` en `C:\Users\Marco\orca\workspaces\<repo>\`, la rama `<rama>`
asociada y el worktree apuntando a esa rama.

### Lanzar worker

```bash
orca orchestration worker-start --spec-file <ruta> --worktree path:<ruta del worktree> --agent opencode --model <modelo> --keep-open
```

Ejemplo completo:
```bash
orca orchestration worker-start \
  --spec-file "C:\Users\Marco\Desktop\mi-amiguito\.orca\tareas\h1-adaptador.md" \
  --worktree "path:C:\Users\Marco\orca\workspaces\terminux\h1-observador" \
  --agent opencode \
  --model "omniroute/codigo" \
  --keep-open
```

Campos:
- `--spec-file`: ruta al fichero de especificación de la tarea (debe existir).
- `--worktree path:<ruta>`: ruta absoluta al worktree donde trabaja.
- `--agent opencode`: solo `opencode` funciona actualmente.
- `--model`: modelo a usar (ver combo `omniroute/codigo` por defecto para código).

### El worker trabaja

- Lee el fichero `--spec-file` para saber qué hacer.
- Trabaja en su pestaña de Orca (no en este chat).
- Puede compilar, editar y hacer tests.
- **No hace commit ni push sin que el chat principal lo pida explícitamente.**
- **Nunca fusiona una PR sin permiso expreso:** nada de `gh pr merge`, auto-merge ni push a
  `main`. Abre la PR, la deja para revisar y entrega con `worker_done`.
- **Devuelve sus dudas al chat principal, nunca las pregunta en su propia pestaña.**
  Desde la consola: `orca orchestration ask --question "<duda>"`, y termina su turno.
  Si la decisión cambia lo que se ve o hace, usa `--wait --timeout-ms 1800000` y no sigue
  hasta tener la respuesta.

### Comunicación con el worker

- `orca orchestration send`: enviar un mensaje al worker en marcha.
- `orca orchestration worker-stop --dispatch <id>`: parar un worker.

### Reglas de proyecto para workers: TDD y SDD

- **SDD:** antes de codificar, lee la spec de la funcionalidad. Si no existe, pregunta al
  chat principal con `orca orchestration ask` antes de implementar. Cita la spec y su
  criterio en tu entrega.
- **TDD para la lógica:** escribe primero el test que falla, muestra el fallo, y solo después
  el código que lo hace pasar. Repite por cada comportamiento.
- **Sin TDD para el aspecto visual:** descríbelo y espera la revisión del usuario en la app.
- **Entrega:** indica qué test falló primero, qué pasó después, y el resultado de build y
  tests. Si el build no compila, no das la tarea por entregada.

## 2. Orden de lectura en este proyecto

`Memory.md` → `PLAN-RECONSTRUCCION.md` (plan activo: reconstrucción en Rust; manda sobre CÓMO,
v2 sobre QUÉ) → `PLAN-M2.md` (especificación del hito en curso) → por secciones concretas
`IDEAS A APLICAR v2.md` (especificación vigente, no hace falta leerla entera).

El código de la app vive en `src\`; la documentación de la app Python anterior se retiró
el 2026-11-01.

## 3. Fuera de este workspace

Este workspace es **solo** `mi-amiguito\`. Los demás proyectos viven en la raíz
(`..\career-ops`, `..\upgrade-sentinel`, `..\BIOS335`, `..\quiz-arena`, `..\production`…):
**no se tocan sin que lo pidas**. Si hay que trabajar en uno de ellos, mandan su propio
`AGENTS.md` o `README` (p. ej. `..\career-ops\AGENTS.md`).

## 4. Reglas duras del workspace

- **Antes de lanzar una build de prueba, cierra cualquier `terminux.exe` en ejecución:**
  si no, `cargo test` falla con «os error 5» y el binario que se prueba es el viejo.
- Windows / PowerShell: **la barra invertida `` ` `` es escape**; no pegues código con
  `python -c` → escríbelo a un fichero.
- No des por hecho un cambio: `cargo build --release`, pruebas, arranque real, log.
- Las capturas/`read` de PNG pueden venir cacheadas → nombres nuevos y verificación por píxeles.
- Sesión de OpenCode compartida: `GET` inocuo, **`POST /prompt` contamina la conversación real**.
- **Código para que el dueño lo lea** (encargo 2026-10-21): **SOLID + KISS/YAGNI** y **sin
  anti-patrones STUPID** (globales mutables, optimización prematura, lógica enrevesada, lo no
  documentado). **Pocos archivos planos y cada uno nace cuando su hito lo necesita** — nada de
  carpetas vacías ni código por adelantar. `cargo fmt` + `clippy` limpios; identificadores en
  inglés, comentarios en español que expliquen el **porqué**. En el chat, mínimo: el código vive
  en ficheros, no en la conversación.
- No uses ramas del worktree principal sin preguntar: rompe la asociación con la rama original.

## 5. Mantenimiento

- `Memory.md` es **la memoria del agente**: sección **A** (estado y siguiente paso), **B** (lo
  que ya se sabe), **C** (registro continuo, más reciente arriba) y **D** (pendientes).
- La sección **C se amplía tras cada acción**; la **A** se reescribe siempre que cambie el
  estado real (fase, siguiente paso, bloqueos).
- `AGENTS.md` (este fichero) es solo la puerta de entrada: no guarda contexto de proyecto.
- Un fichero nuevo de memoria en otra carpeta solo sirve si este fichero apunta a él.

## 6. Git — copias de seguridad

- Repo **local** en `mi-amiguito\` (rama `main`), solo como respaldo del proyecto.
- **NO `git commit` ni `git push` sin orden explícita del usuario** — ni siquiera el commit
  inicial. Preparar sí (`git add`, `.gitignore`, `git status`, revisar diffs); subir, no.
- **El push se hace DESPUÉS de que el dueño revise el código, nunca antes** (regla del
  2026-10-26): si hay funcionalidad nueva, **se espera a que él la vea** — quiere saber
  exactamente qué líneas cambian antes de que suban. Flujo correcto: terminar → verde
  (fmt/clippy/tests) → **avisarle con el resumen de qué ha cambiado y esperar su revisión** →
  solo entonces commit/push si él lo autoriza. Un commit local preparado mientras tanto está
  bien; subirlo, no hasta su visto bueno.
- **Nunca se sube**: `AGENTS.md`, `Memory.md`, `production/` ni nada marcado en `.gitignore`
  (son archivos locales de apoyo/mía, no del proyecto). Si algo de esos aparece en `git status`,
  no se añade: se arregla el `.gitignore`.
- Remoto privado: solo si el usuario dice dónde; antes no hay `remote add`.
- `main` está protegido: sin aprobación explícita, no se toca. El chat principal revisa la PR,
  la prueba, le presenta un resumen con lo que cambia y espera su aprobación; el CI en verde
  no basta.

<!-- antislop:start -->
## antislop
For UI, copy, people, mobile layout, or code comments work, read `antislop.md` (core) and then the skill for the task:
- UI / visual: `skills/antislop-ui/SKILL.md`
- Copy & text: `skills/antislop-copywriting/SKILL.md`
- People: `skills/antislop-human/SKILL.md`
- Mobile / responsive: `skills/antislop-layoutmobile/SKILL.md`
- Code comments: `skills/antislop-code/SKILL.md`
Before starting, follow the core's "Two Usage Modes" section in strict order: explicit session instruction first, then global preference, then ask. For a resolved mode, say `antislop active: <mode> (session override).` or `antislop active: <mode> (global preference).` once before presenting findings or making edits, using the actual mode and source. Acknowledging the user's request without naming the source does not replace this notice.
Only an explicit choice of antislop during or after selects a session mode. A request to review, audit, or avoid file edits does not select a mode; read the global preference in that case. Another skill's mode does not select antislop's mode.
If the mode is unresolved, ask during/after and end the response; wait for the answer before any UI review, planning, or concept. For read-only tasks, put the active-mode notice only at the start of the final answer, never in progress messages. For editing tasks, announce before the first edit and omit it from the final answer.
<!-- antislop:end -->

<!-- setup-proyecto -->

## Instalar dependencias

En un worktree nuevo, antes de verificar nada:

- `.` (rust): `cargo fetch`

## Verificar antes de entregar

Lo mismo que el CI. La tarea no se entrega si algo falla:

- `.` (rust): `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo build`, `cargo test`
- Guardián: `node .github/scripts/guardian.mjs` (ficheros prohibidos, enormes, CRLF; se configura en `.github/guardian.json`)
- Tests borrados: `node .github/scripts/revisar-tests.mjs . --base origin/main` (falla si se borra o desactiva un test existente)

## CI

Cada PR pasa `.github/workflows/ci.yml` (guardian, tests-borrados, secretos). Se espera con una sola llamada: `gh pr checks <número> --watch`.

## Publicar

Solo publica Marco, con **Actions → Publish → Run workflow** en `main` (casilla *Dry run* para ver qué cambiaría). Comando: `null`. Fusionar no publica.

## Nunca se sube

- AGENTS.md
- Memory.md
- production/
- CHANGELOG*.md
- Lo bloquea el guardián (`.github/guardian.json`); si hace falta ampliar la lista, se amplía ahí.
