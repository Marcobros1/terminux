# Especificación técnica definitiva — M2 «Ojos»
**Proyecto:** Terminux  
**Estado:** Diseño cerrado, pendiente de implementación  
**Módulo principal:** `watch.rs`  
**Plataforma objetivo:** Windows  
**Objetivo:** observar cambios relevantes en una carpeta de proyecto y hacer que el búho reaccione de forma discreta, sin leer el contenido de los ficheros ni interferir con la interfaz.

---

## 1. Objetivo y alcance

M2 incorpora el primer observador real de ficheros de Terminux.

La aplicación debe detectar la creación, modificación y eliminación de ficheros admitidos dentro de una raíz autorizada explícitamente mediante un argumento de línea de comandos.

El observador debe:

- Funcionar de forma recursiva dentro de la raíz autorizada.
- Excluir directorios y ficheros sensibles antes de comunicar eventos a la interfaz.
- Consolidar ráfagas de eventos mediante debounce.
- Comunicar los cambios al hilo principal de `winit`.
- Activar los estados y las frases del búho sin interrumpir al usuario.
- Detener la observación de forma limpia al cerrar la aplicación o perder la raíz observada.

### Fuera del alcance de M2

- Leer, abrir, analizar o adjuntar el contenido de ficheros.
- Enviar información por red.
- Ejecutar comandos, herramientas o procesos en respuesta a cambios.
- Observar el teclado o registrar actividad de otras aplicaciones.
- Implementar integración con Git.
- Añadir un sistema de escaneo periódico para reconciliar eventos.
- Incorporar un selector gráfico de carpetas.
- Crear un sistema general de plugins o adaptadores intercambiables.

M2 observa actividad; no inspecciona el trabajo del usuario.

## 2. Decisiones de diseño cerradas

| Decisión | Resolución |
|---|---|
| Selección de raíz | Argumento de línea de comandos |
| Raíz ausente, inválida o inaccesible | Avisar y no iniciar el observador |
| Raíz desaparecida durante la ejecución | Detener la observación y avisar; sin reintentos continuos |
| Nombres en la burbuja | Permitidos solo después de aplicar todos los filtros |
| Contenido de los ficheros | No se lee en M2 |
| Dependencia | `notify` 8.2.1, condicionada a verificar dependencias y compilación |
| Persistencia | No añadir persistencia para la raíz; mantener `state.json` compatible e intacto |
| Recursividad | Sí, dentro de la raíz autorizada |
| Enlaces simbólicos | No seguirlos |
| Debounce | 300 ms por ruta |
| Cooldown de frases | 10 segundos entre reacciones verbales |
| Integración con UI | `EventLoopProxy` y `ApplicationHandler::user_event` |
| Abstracción del observador | Sin `trait` mientras exista un solo adaptador real |
| Flush del debounce | Hilo propio de `watch.rs` con `recv_timeout` al plazo más cercano; `app.rs` no tiene lógica de tiempo |
| Tope de ráfaga | Emitir como máximo cada 2 s aunque la ráfaga continúe |
| Cambio durante cooldown | Se conserva solo el último pendiente y se reproduce al acabar el cooldown, si la burbuja está libre; si no, se descarta |
| Burbuja ocupada | No interrumpir: el cambio se descarta mientras haya texto visible |
| Ayuda sin `--watch-root` | En la burbuja (release no tiene consola) |
| `Removed → Created` | Se permite `exists()` sobre la ruta; es metadato, no contenido |
| Exclusiones y sensibles | Ampliados según §5.2 y §5.4 |
| Frases de M2 | Bancos provisionales (anexo A); cambiables más tarde sin coste |

## 3. Selección y ciclo de vida de la raíz

### 3.1. Argumento de línea de comandos

La aplicación admitirá el argumento:

`--watch-root <ruta>`

Ejemplo:

`terminux.exe --watch-root "C:\Users\usuario\Projects\mi-proyecto"`

La sintaxis debe integrarse con el mecanismo de argumentos existente, si lo hay. No se incorporará una biblioteca adicional de argumentos sin justificarla.

El argumento establece la raíz que el usuario autoriza a observar en esa ejecución. No se debe asumir automáticamente que el directorio de trabajo actual está autorizado.

### 3.2. Ausencia o error de la raíz

Si el argumento no está presente, Terminux continuará funcionando sin observación y explicará cómo activarla. La funcionalidad existente de M0/M1 no debe romperse.

Si la ruta no existe, no es un directorio o no puede observarse por falta de permisos, la aplicación debe comunicar el problema sin iniciar un ciclo de reintentos.

No se modificará `state.json` para almacenar la raíz.

### 3.3. Pérdida de la raíz

Si la raíz desaparece o deja de estar disponible durante la ejecución:

1. Detener la observación activa.
2. Cancelar los eventos pendientes de esa raíz.
3. Comunicar el problema al hilo principal.
4. Mostrar una frase clara en la burbuja.
5. No intentar recuperar la raíz en bucle.

El usuario podrá reiniciar la aplicación con una ruta válida.

## 4. Arquitectura

La arquitectura prevista es:

`notify` → `watch.rs` → `EventLoopProxy<WatchEvent>` → `winit` → `app.rs` → `Pet` / `Persona`

### `watch.rs`

Responsabilidades:

- Crear y mantener el observador.
- Validar y filtrar rutas.
- Clasificar eventos.
- Aplicar debounce.
- Enviar eventos seguros al bucle de la interfaz.
- Gestionar errores y cierre.
- Exponer los tipos mínimos necesarios para la integración.

Interfaz conceptual:

- `start(root, proxy) -> Result<Watcher, WatchError>`
- `WatchEvent`: evento que necesita conocer la interfaz.
- `ChangeKind`: tipo de cambio.
- `Watcher`: propietario del observador y de los recursos asociados.

Los tipos definitivos deben ajustarse a la API real de `notify` 8.2.1 y `winit` 0.30.13.

No introducir `Observer`, `Box<dyn Observer>` ni otros traits sin una segunda implementación real que justifique esa abstracción.

### `app.rs`

Responsabilidades:

- Recibir `WatchEvent` mediante `user_event`.
- Actualizar el estado del búho.
- Elegir una frase adecuada.
- Aplicar el cooldown visual y verbal.
- Gestionar los errores comunicados por el observador.

No debe implementar filtrado de rutas ni lógica de acceso al sistema de ficheros.

### `pet.rs` y `persona.rs`

Reutilizar los estados y mecanismos de diálogo existentes siempre que sea posible. No rediseñar el sistema de animación ni crear una segunda máquina de estados para representar los cambios de ficheros.

## 5. Política de privacidad y filtrado

Todo evento debe pasar los filtros antes de llegar a la interfaz.

### 5.1. Raíz autorizada

Solo se aceptarán rutas pertenecientes a la raíz configurada.

- Rechazar rutas externas.
- No seguir enlaces simbólicos.
- Evitar que la normalización de rutas permita salir de la raíz.
- Considerar las particularidades de las rutas y mayúsculas de Windows.
- No asumir que un evento de `notify` siempre contiene una ruta válida.

Cuando no sea posible demostrar que una ruta pertenece a la raíz autorizada, el evento se descartará.

### 5.2. Directorios excluidos

Como mínimo, excluir:

- `.git`
- `target`
- `node_modules`
- `dist`, `build`, `.venv`, `__pycache__`, `coverage` (decisión 2026-10-28)

La lista debe ampliarse con las exclusiones ya establecidas en el proyecto, sin copiar indiscriminadamente reglas del legado Python.

Las exclusiones deben aplicarse a los componentes de la ruta, no mediante coincidencias parciales que puedan producir falsos positivos o negativos.

### 5.3. Extensiones admitidas inicialmente

Lista blanca inicial:

`rs`, `toml`, `md`, `txt`, `py`, `js`, `ts`, `json`

La comparación no debe depender de que la extensión esté escrita en minúsculas.

Una extensión ausente o no admitida implica descartar el evento. No se debe interpretar esta lista como una clasificación definitiva de todos los ficheros de código de Terminux.

### 5.4. Ficheros sensibles

Denegar siempre, con comparación apropiada para Windows:

- Nombres que comiencen por `.env`.
- Extensiones `.pem` y `.key`.
- Nombres que comiencen por `id_`.
- Nombres que contengan `secret`.
- Nombres que contengan `token`.
- Extensiones `.pfx`, `.p12` y `.kdbx`; nombres que contengan `credentials` o `password` (decisión 2026-10-28).
- La regla de nombre se aplica también a **carpetas**: un directorio sensible (`secrets/`, `tokenizer/`) excluye todo su contenido (decisión 2026-10-28, confirmada por el dueño).

Estas reglas son obligatorias en M2 y no configurables por el usuario.

También deben evaluarse los nombres temporales y las rutas de origen y destino de los renombrados. No se debe permitir que un fichero sensible se anuncie por el hecho de haber sido renombrado a una ruta admitida.

### 5.5. No leer contenido

El observador no debe abrir ni leer los ficheros observados.

Se permite obtener la información estrictamente necesaria para validar la raíz y establecer los límites de observación. No se deben leer bytes, texto, fragmentos ni contenidos para clasificar un fichero.

Los nombres solo pueden comunicarse después de aplicar las reglas de privacidad. Un nombre no admitido nunca debe llegar a la burbuja.

## 6. Eventos y debounce

### 6.1. Tipos de evento

La interfaz necesita distinguir:

- `Created`
- `Modified`
- `Removed`

Los eventos de renombrado deben normalizarse según las capacidades de `notify`. Cuando sea necesario, se representarán como eliminación del origen y creación del destino, filtrando ambas rutas de forma independiente.

### 6.2. Debounce

Aplicar un debounce de 300 ms por ruta.

Una ráfaga de cambios en una ruta durante ese intervalo debe producir como máximo una notificación consolidada una vez transcurrido el intervalo sin nuevos eventos.

El debounce debe implementarse mediante una función comprobable con un instante proporcionado como parámetro. Los tests unitarios no deben necesitar dormir durante cientos de milisegundos.

### 6.3. Transiciones de eventos

Definir y probar estas combinaciones:

| Secuencia dentro de la ráfaga | Resultado |
|---|---|
| `Created` → `Modified` | `Created` |
| `Created` → `Removed` | Cancelar la notificación si el fichero no llega a persistir |
| `Modified` → `Removed` | `Removed` |
| `Removed` → `Created` | Tratar como posible reemplazo y emitir un cambio coherente con el estado final |

Si los eventos no permiten determinar el estado final con seguridad, se debe preferir una notificación genérica antes que afirmar un resultado incorrecto.

### 6.4. Agrupación visual y cooldown

El debounce por ruta y la agrupación visual son mecanismos distintos.

- El debounce reduce eventos repetidos de una ruta.
- La agrupación visual evita que una ráfaga de varios ficheros provoque múltiples frases.
- El cooldown impide emitir frases consecutivas con menos de 10 segundos de separación.

Los eventos filtrados no pueden producir reacciones. Las notificaciones suprimidas por el cooldown no deben almacenarse para reproducirse más tarde como una cola de frases obsoletas.

## 7. Integración con el búho

Cuando llegue un evento válido:

1. `app.rs` recibe el evento en el hilo principal.
2. Se actualiza el estado del búho utilizando las API existentes.
3. Se selecciona una frase apropiada para el tipo de cambio.
4. Si el nombre ha superado los filtros, puede incluirse en la burbuja.
5. Se respeta el cooldown y se evita interrumpir un diálogo activo.

La ausencia de eventos no debe producir frases periódicas.

La pérdida de la raíz debe generar un aviso específico y no simular una actividad de escritura.

Los cambios no deben provocar reactivaciones continuas del búho ni mantenerlo permanentemente en `Writing`.

## 8. Dependencia `notify`

Se autoriza evaluar e incorporar `notify` 8.2.1, sujeto a la verificación previa de dependencias y compilación.

Antes de modificar `Cargo.toml`:

1. Comprobar la versión efectiva de Rust y el estado del `Cargo.lock`.
2. Verificar la compatibilidad de la versión elegida con Windows y las versiones de `winit` existentes.
3. Revisar las características predeterminadas y las dependencias transitivas.
4. Determinar si es posible desactivar características innecesarias sin perder la observación requerida.
5. Comprobar la compilación real en el entorno disponible.

No afirmar que el árbol de dependencias está verificado hasta haber ejecutado las comprobaciones correspondientes.

Si la compilación falla o el coste de dependencias resulta incompatible con las restricciones del proyecto, detenerse y presentar el diagnóstico antes de sustituir la biblioteca o rediseñar el observador.

## 9. Gestión de errores y cierre

Los errores de inicialización, pérdida de la raíz, acceso denegado y fallo de envío deben tratarse explícitamente.

`Watcher` será propietario de los recursos del observador y garantizará el cierre de acuerdo con la API real de `notify`.

El uso de `Drop` no debe considerarse prueba suficiente de cierre correcto: se debe verificar el comportamiento real al cerrar Terminux mientras llegan eventos.

No deben quedar hilos activos, eventos pendientes ni reintentos continuos después de detener la observación.

El observador tampoco debe bloquear el hilo de la interfaz durante su inicialización, ejecución o cierre.

## 10. Plan de implementación

Cada paso debe completarse y verificarse antes de iniciar el siguiente.

### Paso 0 — Inspección previa

- Revisar `Cargo.toml`, `Cargo.lock`, `app.rs`, `pet.rs`, `persona.rs` y el punto de entrada.
- Confirmar la API real de `winit` y la forma de gestionar argumentos.
- Verificar la política de persistencia y el estado actual de `state.json`.
- No modificar código.

### Paso 1 — Filtro puro

Implementar y probar la aceptación de rutas.

Casos mínimos: raíz válida, ruta externa, directorio excluido, extensión no admitida, nombre sensible, mayúsculas, enlaces simbólicos y rutas de renombrado.

### Paso 2 — Debounce puro

Implementar la consolidación de eventos con tiempo controlable.

Probar la ráfaga de cinco eventos en 200 ms, las transiciones descritas en §6 y la cancelación de notificaciones pendientes.

### Paso 3 — Adaptador `notify`

Incorporar la dependencia una vez superada la verificación de §8.

Usar directorios temporales reales para probar creación, modificación, renombrado y eliminación. Las pruebas no deben depender del orden exacto ni de un número fijo de eventos del sistema operativo.

### Paso 4 — Integración con `winit`

Conectar `EventLoopProxy` y `ApplicationHandler::user_event`.

Comprobar la entrega de eventos, el manejo de errores y que toda actualización de UI se produce en el hilo principal.

### Paso 5 — Integración visual

Activar los estados existentes del búho, introducir frases coherentes y comprobar que no se interrumpen diálogos ni se generan reacciones repetitivas.

### Paso 6 — Errores y cierre

Probar raíz inaccesible, raíz eliminada, errores del observador, cierre durante una ráfaga y fallo de envío de eventos.

### Paso 7 — Rendimiento y revisión

Medir CPU y memoria en condiciones documentadas, ejecutar toda la batería de tests y revisar los cambios del repositorio.

Preparar un commit local solo después de verificar el estado del repositorio y respetar las reglas existentes del proyecto. No hacer `push`.

## 11. Criterios de aceptación

M2 se considera terminado únicamente cuando se cumplan todos los criterios aplicables.

### Funcionalidad

- [ ] La aplicación acepta `--watch-root <ruta>`.
- [ ] Sin argumento, Terminux sigue funcionando sin observar una carpeta.
- [ ] La raíz válida se observa de forma recursiva.
- [ ] Los ficheros admitidos generan eventos coherentes.
- [ ] La creación, modificación, renombrado y eliminación están cubiertos.
- [ ] El búho reacciona en la interfaz real.
- [ ] El cooldown evita frases repetitivas.
- [ ] Los diálogos existentes no se interrumpen.

### Privacidad

- [ ] No existe ninguna lectura del contenido de los ficheros observados.
- [ ] Las rutas externas se descartan.
- [ ] No se siguen enlaces simbólicos.
- [ ] Los directorios excluidos y ficheros sensibles no generan reacciones.
- [ ] Los nombres solo llegan a la UI después del filtrado.
- [ ] No se introduce comunicación de red ni captura de teclado.
- [ ] Los errores no filtran nombres sensibles en mensajes o logs.
- [ ] Las pruebas de privacidad cubren tanto eventos normales como renombrados.

### Estabilidad

- [ ] Los tests unitarios de filtro y debounce son deterministas.
- [ ] Los tests de integración usan el sistema de ficheros real en directorios temporales.
- [ ] El fallo de inicialización no bloquea la aplicación.
- [ ] La desaparición de la raíz detiene la observación sin reintentos continuos.
- [ ] El cierre de Terminux no deja recursos de observación activos.
- [ ] `cargo fmt`, `cargo clippy -- -D warnings` y la batería de tests pasan.
- [ ] Se verifica una compilación real en Windows.

### Rendimiento

- [ ] CPU en reposo inferior al 1 % durante una medición reproducible.
- [ ] Consumo de memoria total no superior a 40 MB, si se confirma que este es el presupuesto vigente del proyecto; registrar por separado el consumo incremental de M2.
- [ ] No se observa una degradación significativa de la respuesta de la interfaz durante ráfagas de eventos.

### Integridad del proyecto

- [ ] No se modifica `state.json` para almacenar la raíz.
- [ ] No se rompe la persistencia existente.
- [ ] No se introducen traits, escaneos periódicos ni dependencias adicionales sin justificación.
- [ ] Se revisan todos los cambios antes de crear un commit local.
- [ ] No se realiza ningún `push`.

## 12. Contradicciones y cuestiones pendientes

Las decisiones principales quedan cerradas, pero deben respetarse las siguientes condiciones:

1. **Persistencia:** la raíz se proporciona por CLI; no debe guardarse en `state.json`. Cualquier necesidad de modificar el formato requerirá justificar su compatibilidad y solicitar aprobación antes del cambio.
2. **Compatibilidad de `notify`:** la versión está autorizada de forma condicionada, no declarada como verificada. Se debe inspeccionar y compilar antes de confirmar su integración.
3. **Nombres en la burbuja:** mostrar nombres está permitido, pero no elimina la obligación de filtrar tanto el origen como el destino de los eventos.
4. **Eventos del sistema operativo:** `notify` puede agrupar, duplicar o expresar de distintas formas determinados cambios. La implementación debe normalizarlos sin asumir una secuencia única.
5. **Presupuesto de memoria:** el límite de 40 MB debe contrastarse con el presupuesto vigente y medirse con un método definido antes de usarlo como criterio de bloqueo.
6. **Documentación heredada:** `CONTEXTO-AGENTE.md` y `EJECUCION.md` describen una aplicación Python anterior. No deben utilizarse como especificación de implementación de M2 en Rust.
7. **Seguridad de rutas:** la comprobación de pertenencia a la raíz y la política de enlaces deben ajustarse a las garantías reales del sistema operativo. Si una condición no puede demostrarse, se descarta el evento.
8. **Contenido de ficheros:** cualquier funcionalidad de lectura o adjunto queda fuera de M2 y requiere un diseño de permisos independiente.

## 12.1. Decisiones cerradas el 2026-10-28

Resuelven los bloqueantes de la revisión previa:

1. **Flush del debounce:** hilo propio en `watch.rs` con `recv_timeout`. Sin temporizador de winit.
2. **Tope de ráfaga:** 2 s. Una ráfaga continua emite como máximo una notificación cada 2 s.
3. **Cooldown:** se guarda solo el último pendiente. Se reproduce al acabar el cooldown únicamente si la burbuja está libre; si no, se descarta. No hay cola.
4. **Burbuja ocupada:** no se interrumpe. El cambio se descarta mientras haya texto visible.
5. **Ayuda sin raíz:** en la burbuja. Release no tiene consola, así que no se usa `ui::log` para esto.
6. **`Removed → Created`:** se permite `exists()` sobre la ruta. Solo metadato. **Cerrado (opción A, confirmada el 2026-10-29):** la comprobación la hace el adaptador de `notify` al emitir, no el `Debouncer`. Si la ruta ya no existe, el cambio pasa a `Removed`. El `Debouncer` se mantiene sin acceso al disco. Desfase aceptado: unos milisegundos entre la emisión y la comprobación.
7. **Variantes de error:** `WatchEvent` incluye al menos `RootLost` y `Failure`, además de `Changed`.
8. **Frases:** anexo A, provisionales.

## Anexo A — Bancos de frases de M2 (provisionales)

Los nombres solo llegan a la burbuja después de pasar todos los filtros de §5.

- **Creado:** «Nuevo en el proyecto: {nombre}. Lo he anotado.» · «Ha aparecido {nombre}. Cuando quieras, lo miramos.»
- **Guardado:** «Has guardado {nombre}. Lo he visto.» · «Cambios en {nombre}. Sigo aquí.»
- **Borrado:** «Se ha quitado {nombre}. Si fue sin querer, dime y lo vemos.»
- **Raíz perdida:** «Ya no encuentro la carpeta que me diste. Revisa la ruta y vuelve a abrirme con --watch-root.»
- **Ayuda sin raíz:** «Para vigilar una carpeta, arráncame con --watch-root <ruta>. Mientras tanto, solo te acompaño.»

Pendiente de verificar en el Paso 5: que los nombres largos caben en el ancho de burbuja.

## 13. Condición para iniciar la implementación

Esta especificación define el alcance autorizado de M2, pero **no autoriza a empezar a modificar el repositorio sin completar primero el Paso 0**.

La primera tarea de implementación será verificar el estado real del proyecto, las APIs y las dependencias. Si aparece una contradicción con esta especificación, las reglas canónicas del proyecto o la arquitectura existente, se detendrá el trabajo y se documentará el conflicto en lugar de resolverlo mediante cambios silenciosos.

El resultado esperado es un observador de ficheros pequeño, verificable, de bajo consumo y respetuoso con la privacidad, integrado con Terminux sin alterar innecesariamente M0/M1.
