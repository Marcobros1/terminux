# amiguito

Un compañerito virtual que vive en una **ventanita flotante** de tu escritorio,
esperando a que le hables mientras programas. No es una web: es una aplicación
de escritorio en Python que habla con **los modelos de OpenCode** y puede
**leer tu código**.

El cuerpo está dibujado con **figuras vectoriales** (elipses, polígonos,
súperelipses, arcos) calculadas a cada fotograma con Pillow. No hay ninguna
imagen ni ilustración importada.

```
mi-amiguito/
├── amiguito.py     ← la aplicación (un solo archivo)
├── iniciar.bat     ← doble clic para arrancarla
└── README.md       ← esto
```

`index.html` es el prototipo web descartado; puedes borrarlo.

## Arrancar

Doble clic a **`iniciar.bat`**. Necesitas OpenCode Desktop abierto (ahí están
los modelos).

| Acción | Cómo |
|---|---|
| Ocultar / mostrar | `Ctrl + Shift + A` |
| Mover la ventana | arrastra la cabecera o al bicho |
| Hablar | escribe y pulsa `Enter` |
| Cerrar | botón `×` |

## Qué ve de ti

- **La carpeta del proyecto** que fijes (botón `carpeta`). Con eso el modelo
  puede usar sus herramientas `read`, `grep` y `glob` para mirar tu código de
  verdad y responder con fundamento.
- **El archivo en el que estás**: lee el título de la ventana activa
  (VS Code, Sublime, IntelliJ…) y, si reconoce un archivo, te lo adjunta solo.
  Si quien está en primer plano eres tú —escribiendo en el muñeco—, se queda
  con la última ventana de verdad: nunca se confunde contigo. Se activa y
  desactiva con el chip `archivo`.
- **Lo que copies**: con `selección` pega en el siguiente mensaje el portapapeles
  (útil para mandar un trozo de código concreto).
- **Menciones**: escribe `@ruta/del/archivo.py` y lo adjunta.

Toda la conversación se recuerda entre arranques: la sesión en OpenCode es
persistente y el widget guarda además sus últimas frases en
`%APPDATA%\amiguito\state.json`.

## Qué te cuenta mientras trabaja

El pie de la ventana es su piloto de estado: no se queda mudo mientras piensa.

| Momento | Lo que pone en el pie |
|---|---|
| al arrancar | `indexando tu carpeta…` → `listo · N archivos en la carpeta` |
| al mandar un mensaje | `adjuntando index.html` → `hablando con OpenCode…` → `esperando la respuesta…` |
| mientras trabaja | `leyendo index.html`, `editando styles.css`, `buscando «flex» en tu código`, `ejecutando «npm run build»`, `redactando la respuesta…` |
| al terminar | `respondido en 8 s` (aguanta 5 s y luego vuelve a `viendo: archivo`) |

Lo que adjunta también se anota en la conversación, en una línea en cursiva:
`adjuntado: index.html · 240 lineas`. Y las respuestas se muestran sin el
adorno de markdown —`**negrita**`, `` `código` ``, cercas ```` ``` ````— con
`plain_md()`, para que en la burbuja grande se lea texto y no símbolos.

Por dentro: cada segundo y pico se miran los mensajes nuevos del turno y
`activity_of()` traduce la herramienta que está en marcha a una frase. El
hilo de red solo comunica con la interfaz por la cola `q` (`status`,
`notice`, `note`): nada de tocar Tk desde otro hilo, y el sondeo de la
ventana activa no pisa el pie mientras hay un turno en marcha.

## Seguridad

La sesión se crea con permisos explícitos:

| Acción | Permiso |
|---|---|
| leer / buscar / listar | libre |
| editar o crear archivos | **pregunta en el widget** |
| ejecutar comandos | **pregunta en el widget** |
| web | **pregunta en el widget** |
| leer fuera de la carpeta del proyecto | **pregunta en el widget** |
| leer `*.env` | bloqueado |

Si pide algo de eso aparece una ventana de aprobación con `permitir una vez` o
`no permitir`. Nunca actúa sin que tú lo decidas.

Nota técnica: usar `shell: deny` rompe el tier gratuito de OpenCode (error
403 `FreeTierError`, reproducido), por eso se usa `ask` en lugar de `deny`.

## Personalizar

Dentro de `amiguito.py`:

- **Cómo es**: clase `Pet` (`render`) — es puro cálculo geométrico: cuerpo de
  súperelipse en grafito mate, placa de la cara en hueso (`rounded_rectangle`),
  ojos, boca en arcos y piloto de estado. Ahí cambias proporciones, colores y
  animaciones. Ojo con Pillow: `ImageDraw.Draw(im, "RGBA")` **no funde**
  transparencias, las sustituye y deja agujeros; por eso las capas semitransparentes
  (aura, volumen, placa) se dibujan aparte y se componen con `alpha_composite`.
- **Cómo es de su personalidad**: constante `PERSONA` (se envía una sola vez al
  abrir sesión; después habla solo con lo que va acumulando).
- **Colores del panel**: constantes `BG`, `PANEL`, `TEXT`, `ACCENT`, `WARN`.
- **Tamaño**: `WIDTH`, `PET_H`, `CHAT_H` y los anchos de línea `WRAP` en
  píxeles lógicos; la función `S()` los multiplica por el escalado de tu
  pantalla (100/125/150 %) y la app se declara consciente del DPI, así el
  texto sale nítido en vez de estirado. Las fuentes van en los `font=` de la
  interfaz: **16 pt** cabecera, **14 pt** burbujas y campo de entrada,
  **13 pt** pie de estado, **12 pt** chips y avisos.
- **Animación**: `FRAME_MS` marca el ritmo (16 ms = 60 fps) y el presupuesto
  se ajusta solo a lo que cuesta cada frame. Los fotogramas que salen iguales
  no se vuelven a pintar, y la CLI se lanza con `CREATE_NO_WINDOW` (`_RUN_KW`)
  para que no se abran ventanas de terminal.

## Problemas

- **"sin conexión · abre OpenCode Desktop"**: el CLI no llega al servidor.
  Comprueba con `opencode api get /api/info`.
- **Frase de error del modelo**: el tier gratuito a veces rechaza peticiones.
  Reinicia OpenCode Desktop.
- Log completo en `%APPDATA%\amiguito\amiguito.log`.
