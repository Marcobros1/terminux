# Amiguito — extracto de ejecución

> **Para empezar sin leer las 3.800 líneas de `IDEAS A APLICAR v2.md`** (que sigue siendo la
> fuente completa: los números § son los suyos). Si este extracto y v2 discrepan, **manda v2**.
> Antes que todo: leer `Memory.md` en la raíz del workspace.
> Última actualización: **2026-10-02**.

---

## 0. Antes de tocar nada

1. Lee `Memory.md` (raíz del workspace) — obligatorio.
2. ¿La app está abierta? Si lo está, ese proceso tiene **código viejo** cargado:

```powershell
Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -match 'amiguito' }
```

3. Estado actual: **pre-Fase 1, línea base verde** (2026-10-02: `py_compile` + `test_md` +
   `test_activity` + `test_reports` + `test_shot` en verde, log sin excepciones, 62 fps).

---

## 1. Reglas absolutas (§4) — prioridad sobre cualquier mejora

1. **DPI**: nunca `root.tk.call("tk", "scaling", …)`; toda medida pasa por `S()`; awareness
   `SetProcessDpiAwareness(2)`.
2. **Tk solo en el hilo principal**: worker → `self.q` → `_pump` → Tk. Nunca Tk desde un hilo.
3. Mantener `_RUN_KW` con `CREATE_NO_WINDOW` (sin él reaparecen ventanas de terminal).
4. Mantener `Pet.signature()` (es lo que lleva de 10 a 62 fps).
5. `shell: ask`, **jamás** `shell: deny` (rompe el tier gratuito → 403 `FreeTierError`).
6. No alterar la prioridad de `activity_of()` ni la interpretación de `idle` (cierra el turno).
7. **Comprobar siempre si `amiguito.py` está en ejecución** antes de modificarlo.

---

## 2. Orden de fases (§101) — no cambiar sin motivo técnico

```text
F1  estabilidad + tests + defectos actuales
 ↓
F1.5 separación PetWindow / CompanionWindow   (+ adelantar señales baratas, §114)
 ↓
F2  movimiento + animación + presencia
 ↓
F2.1 fuentes de señales reales
 ↓
F3  Director heurístico
 ↓
F3.1 Director + OpenCode en sesión independiente   (entrega APAGADO, §111)
 ↓
F3.2 presupuestos + permisos + seguridad   (activación solo después, §111)
 ↓
F4  memoria   →   F5 productividad   →   F6 personalidad
```

---

## 3. "Hecho" es (§104)

Una fase no está terminada porque el código exista. Está terminada cuando:

1. compila; 2. las pruebas pasan; 3. la aplicación real arranca; 4. el comportamiento esperado
puede demostrarse; 5. los fallos tienen fallback; 6. no viola las reglas de compatibilidad;
7. no introduce interrupciones no autorizadas; 8. no introduce permisos inesperados;
9. el rendimiento sigue dentro del presupuesto; 10. la documentación refleja el comportamiento real.

---

## 4. Checklist de cada cambio (§105)

**Antes:** ¿la app está abierta? · ¿qué parte existente voy a tocar? · ¿hay una prueba que cubra
esto? · ¿necesito una nueva señal? · ¿necesito OpenCode?

**Durante:** Tk solo en hilo principal · DPI mediante `S()` · `Pet.signature()` intacto ·
`CREATE_NO_WINDOW` intacto · no alterar el contrato de OpenCode sin comprobarlo.

**Después:** `py_compile` · tests · aplicación real · log · captura si afecta a la UI · rendimiento.

---

## 5. Criterios de aceptación ya fijados

- **Fase 1 (§62):** `py_compile` y `test_reports` + `test_shot` en verde · la app arranca ·
  `PERSONA` no aparece como mensaje del usuario · `choose_project()` limpia bien · los no-op
  tienen feedback · los archivos nuevos se detectan · avisos con contraste suficiente · sin
  roturas de DPI, de `Pet.signature()` ni ventanas de consola · sin Tk desde workers.
- **Fase 1.5 (§107.5):** `test_shot` ampliado a dos ventanas: ambas en pantalla, DPI correcto
  en cada una, 60 fps con panel abierto **y** cerrado, pastilla y hotkey OK, `geometry` antigua
  restaurándose.
- **Fase 2 (§114):** 60 fps medidos andando y quieto, con panel abierto y cerrado · sin salir
  de la zona válida ni solaparse con la pastilla · 24 h sin subir memoria ni CPU (referencia 7 %)
  · cada comportamiento demostrable con el modo debug.

---

## 6. Errores típicos (no volver a cometerlos)

- Fijar `tk scaling` → la letra se queda a la mitad en pantallas al 150 %.
- Dejar `shell: deny` → el tier gratuito devuelve 403 y nada funciona.
- Quitar `Pet.signature()` → caída a ~10 fps.
- Quitar `_RUN_KW` → ventanas de terminal apareciendo al pensar.
- Enviar un `POST /prompt` a la sesión real solo para probar → contamina la conversación.
- Confiar en `read` de un PNG (puede venir cacheado) → verificar por píxeles y con nombres nuevos.

---

## 7. Índice de secciones de `IDEAS A APLICAR v2.md`

Número de secciones: 117

- §0 Propósito de este documento
- §1 Visión
- §2 Principio rector
- §3 Estado actual
- §4 Reglas absolutas de compatibilidad
- §5 Cambio arquitectónico principal: separar personaje y panel
- §6 Fuentes reales de señales
- §7 Ventana activa
- §8 Archivo activo
- §9 Git
- §10 Actividad de OpenCode
- §11 Resultado de un turno
- §12 Permisos
- §13 Temporizador
- §14 Mensajes del usuario
- §15 Matriz de señales
- §16 EventBus
- §17 Niveles de inteligencia
- §18 El cerebro lento: sesión separada
- §19 Presupuesto de razonamiento autónomo
- §20 Presupuesto de interrupciones
- §21 Prioridad de interrupciones
- §22 El Director
- §23 Estados del Director
- §24 Decisiones estructuradas
- §25 `none` es una decisión válida
- §26 El Director no puede inventar contexto
- §27 Sistema de permisos autónomos
- §28 Regla crítica de permisos
- §29 Context Manager
- §30 Niveles de contexto
- §31 Privacidad del contexto
- §32 Transparencia
- §33 Memoria
- §34 Memoria selectiva
- §35 Memoria episódica
- §36 Memoria semántica
- §37 Estado emocional interno
- §38 Mood y señales
- §39 Sistema de ánimo y apoyo
- §40 Regla para frases espontáneas
- §41 Ejemplo correcto
- §42 Movimiento
- §43 AnimationController
- §44 BehaviourController
- §45 El escritorio como espacio
- §46 Comportamiento WANDER
- §47 Cursor
- §48 Mirada
- §49 Focus Mode
- §50 Tareas
- §51 Recordatorios
- §52 Git
- §53 Diario de trabajo
- §54 Preguntas futuras
- §55 Arquitectura de módulos
- §56 Estrategia de refactor
- §57 Tests
- §58 Fake OpenCode
- §59 Fake Windows
- §60 Fake Clock
- §61 Pruebas mínimas de Director
- §62 Criterio de aceptación de la Fase 1
- §63 Fase 1 — Estabilidad
- §64 Fase 1.5 — Ventana partida
- §65 Fase 2 — Presencia
- §66 Fase 2.1 — Señales
- §67 Fase 3 — Director heurístico
- §68 Fase 3.1 — OpenCode Director
- §69 Fase 3.2 — Presupuesto
- §70 Fase 4 — Memoria
- §71 Fase 5 — Productividad
- §72 Fase 6 — Personalidad
- §73 Multi-monitor y DPI
- §74 Rendimiento
- §75 Modo oculto/pastilla
- §76 Red y OpenCode
- §77 Reintentos
- §78 Markdown
- §79 Transparencia del contexto
- §80 No-op de interfaz
- §81 Accesibilidad
- §82 Internacionalización
- §83 Registro
- §84 Observabilidad del Director
- §85 Modo debug
- §86 Seguridad
- §87 Acciones destructivas
- §88 OpenCode como razonador, no como sistema operativo
- §89 Regla de coste
- §90 Ejemplo completo
- §91 Ejemplo de acción que NO debe ocurrir
- §92 Ejemplo de exceso de autonomía
- §93 Ejemplo de memoria
- §94 Ejemplo de personalidad
- §95 Principio de no repetición
- §96 Principio de estabilidad
- §97 Fallbacks
- §98 Tiempo máximo del Director
- §99 No depender del Director para animación
- §100 Arquitectura final
- §101 Orden definitivo de implementación
- §102 Qué NO hacer todavía
- §103 Riesgos principales
- §104 Definición de "hecho"
- §105 Checklist de cada cambio
- §106 Regla para futuros agentes
- §107 Reparto técnico de la ventana partida
- §108 Panel oculto y eventos que exigen atención
- §109 Destino visual de `speak` y qué cuenta como interrupción
- §110 Canal de salida del Director
- §111 Orden de activación del razonador autónomo
- §112 Cuota compartida del Tier gratuito
- §113 Superficie de configuración
- §114 Ajuste del orden: señales mínimas antes de Fase 2
- §115 Operativa de este documento
- §116 Principio final

