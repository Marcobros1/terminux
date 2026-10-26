//! Pintura del overlay: layout de M1 (chrome + muñeco + burbuja) y primitivas
//! de texto (glifos, envoltura).
//!
//! **Por qué existe este fichero:** `ui.rs` rebasó las ~400 líneas que fija el
//! plan §2 para partirse por responsabilidad — `ui.rs` se queda con la
//! MAQUINARIA (ventana, DIB, presentación) y aquí vive lo que se PINTA.
//!
//! Layout de M1 (todo en píxeles lógicos, después × escala):
//!
//! ```text
//! ┌ $ terminux_ ─────────── × ┐  ← chrome: barra con el prompt parpadeante
//! │                           │    (= zona de arrastre)
//! │  [muñeco]  ( burbuja )    │  ← muñeco a la izquierda; la burbuja de la
//! │               ▲ cola      │    personalidad aparece cuando habla
//! └───────────────────────────┘
//! ```

use fontdue::{Font, Metrics};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use crate::pet::{PetVisual, draw as draw_pet};

// ── Medidas de diseño (lógicas, al 100 % de escala) ───────────────────────

/// Margen entre el borde de la ventana y el panel: las esquinas quedan en
/// alfa 0 y así se ve que el overlay es translúcido de verdad.
pub(crate) const PANEL_MARGIN: f64 = 10.0;
/// Alto lógico de la barra de chrome. Es ALSO la zona de arrastre: el usuario
/// solo mueve la mascota tirando de esta barra (como de una barra de título).
const CHROME_H: f64 = 20.0;
/// Tamaño lógico de la letra del chrome (el prompt de la barra).
const CHROME_PX: f64 = 12.0;
/// Tamaño lógico de la letra de la burbuja.
const BUBBLE_PX: f64 = 11.0;
/// Separación lógica entre letra de chrome y borde del panel.
const CHROME_PAD: f64 = 6.0;
/// Relleno lógico por dentro de la burbuja.
const BUBBLE_PAD: f64 = 6.0;

// ── Paleta (misma familia que el muñeco) ──────────────────────────────────

/// Fondo del panel: negro de terminal casi opaco (232 deja entrever un 9 % del
/// escritorio: el panel «está sobre» la mesa, no recortado).
const PANEL: [u8; 4] = [24, 27, 35, 232];
/// Barra de chrome, un punto más oscura que el panel.
const CHROME_BG: [u8; 4] = [16, 18, 24, 255];
/// Línea divisoria entre chrome y cuerpo.
const DIVIDER: [u8; 4] = [46, 52, 64, 255];
/// Verde fosforito de terminal (prompt, ojos, «z»).
const GREEN: (u8, u8, u8) = (134, 232, 164);
/// La «×» decorativa de la derecha del chrome (pinta de ventana).
const CHROME_GLYPH: (u8, u8, u8) = (110, 116, 128);
/// Borde de la burbuja.
const BUBBLE_EDGE: [u8; 4] = [72, 80, 100, 255];
/// Relleno de la burbuja.
const BUBBLE_BG: [u8; 4] = [38, 42, 54, 242];
/// Letra de la burbuja.
const BUBBLE_TEXT: (u8, u8, u8) = (204, 210, 218);

/// Lo que hay que pintar en un fotograma.
///
/// Es LA FIRMA anti-repintado: `Overlay` solo vuelve a dibujar si esta escena
/// difiere de la anterior. Por eso `pet` es `PetVisual` (fase binaria) y no un
/// reloj: si la escena no cambia, no hay píxeles nuevos y pintar costaría CPU
/// sin que nadie lo note (lección medida en M0: 2,73 % -> 0,20 %).
#[derive(Clone, PartialEq, Debug)]
pub struct Scene {
    /// ¿El cursor del prompt está encendido en este fotograma?
    pub cursor_on: bool,
    /// Fotograma de animación del muñeco (estado + fase).
    pub pet: PetVisual,
    /// Texto de la burbuja; `None` = el muñeco está en silencio.
    pub bubble: Option<String>,
}

/// ¿Está el clic lógico `(x, y)` en la barra de chrome (zona de arrastre)?
///
/// `window_width` en píxeles lógicos. El resto de la ventana NO arrastra:
/// ahí en M1 no hay nada que hacer con un clic (M2/M3 añadirán acciones).
pub fn is_drag_zone(x: f64, y: f64, window_width: f64) -> bool {
    let left = PANEL_MARGIN;
    let right = window_width - PANEL_MARGIN;
    let top = PANEL_MARGIN;
    let bottom = PANEL_MARGIN + CHROME_H;
    x >= left && x <= right && y >= top && y <= bottom
}

/// Ancho lógico de la zona de la `×` de cierre (un poco más ancha que el
/// glifo para dar holgura al clic; vive dentro de la barra de chrome).
const CLOSE_W: f64 = 22.0;

/// ¿Está el clic lógico `(x, y)` en la `×` de cierre de la barra?
///
/// La × está en el extremo derecho del chrome (`draw_frame` la pinta a
/// `window_width − margen − 13`). Esta zona se comprueba ANTES que la de
/// arrastre: la × está dentro de la barra y el clic en ella cierra.
pub fn is_close_zone(x: f64, y: f64, window_width: f64) -> bool {
    let left = window_width - PANEL_MARGIN - CLOSE_W;
    let right = window_width - PANEL_MARGIN;
    let top = PANEL_MARGIN;
    let bottom = PANEL_MARGIN + CHROME_H;
    x >= left && x <= right && y >= top && y <= bottom
}

/// Rellena un rectángulo (ya en píxeles físicos). `color` es `[r, g, b, a]`.
///
/// Centraliza las 4 líneas de tiny-skia que hacen falta para pintar un
/// rectángulo: sin este helper cada rect del proyecto repetiría lo mismo.
pub(crate) fn fill(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
    // `Rect::from_xywh` devuelve `None` con tamaños negativos/cero: los
    // rectángulos degenerados se ignoran en vez de petar.
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

/// Pinta el fotograma completo del overlay: panel, chrome, muñeco y burbuja.
pub fn draw_frame(pixmap: &mut Pixmap, scale: f64, font: Option<&Font>, scene: &Scene) {
    // El pixmap ya está en píxeles FÍSICOS (lo creó winit con el tamaño real),
    // por eso el diseño lógico se multiplica por la escala (1.5 al 150 %).
    let s = scale as f32;
    let width = pixmap.width() as f32;
    let height = pixmap.height() as f32;
    let margin = (PANEL_MARGIN * scale) as f32;
    let panel_w = width - 2.0 * margin;
    let panel_h = height - 2.0 * margin;

    // Panel: no llega a las esquinas (ahí queda alfa 0 = translucidez real).
    fill(pixmap, margin, margin, panel_w, panel_h, PANEL);

    // ── Chrome: barra con el prompt `$ terminux` + cursor parpadeante ─────
    let chrome_h = (CHROME_H * scale) as f32;
    fill(pixmap, margin, margin, panel_w, chrome_h, CHROME_BG);
    // Divisor: 1 px lógico bajo la barra.
    fill(pixmap, margin, margin + chrome_h, panel_w, s, DIVIDER);

    let chrome_px = (CHROME_PX * scale) as f32;
    if let Some(font) = font {
        // El cursor es una letra más del prompt: `_` encendido / apagado.
        let title = if scene.cursor_on {
            "$ terminux_"
        } else {
            "$ terminux"
        };
        // Centrado óptico de la línea en la barra (glifos apoyan en la
        // baseline; `px * 0.35` baja el texto al centro real del rectángulo).
        let baseline = margin + chrome_h * 0.5 + chrome_px * 0.35;
        draw_text(
            pixmap,
            font,
            title,
            margin + (CHROME_PAD * scale) as f32,
            baseline,
            chrome_px,
            GREEN,
        );
        // La «×» decorativa de la derecha: da la pinta de ventana sin ser
        // interactiva (M0 no tiene botones de verdad).
        draw_text(
            pixmap,
            font,
            "×",
            width - margin - (13.0 * scale) as f32,
            baseline,
            chrome_px,
            CHROME_GLYPH,
        );
    }

    // ── Cuerpo: muñeco a la izquierda, burbuja a la derecha ───────────────
    let body_y = margin + chrome_h + s; // bajo la barra y su divisor
    let body_h = (height - margin) - body_y;
    let pet_w = crate::pet::box_width() * s;
    let pet_h = crate::pet::box_height() * s;
    let pet_x = margin + (8.0 * scale) as f32;
    // Centrado vertical del muñeco dentro del cuerpo: sobra la mitad arriba
    // y la mitad abajo (`(cuerpo - caja) / 2`).
    let pet_y = body_y + (body_h - pet_h) * 0.5;
    draw_pet(pixmap, scale, (pet_x, pet_y), scene.pet, font);

    // La burbuja ocupa lo que queda a la derecha del muñeco. El `Rect` de
    // tiny-skia agrupa sus 4 medidas en un valor (evita una firma de 8
    // argumentos, que clippy rechaza justamente por ilegibles).
    let bubble_x = pet_x + pet_w + (8.0 * scale) as f32;
    let bubble_w = (width - margin) - bubble_x;
    if let Some(text) = &scene.bubble
        && let Some(font) = font
        && let Some(area) = Rect::from_xywh(bubble_x, body_y, bubble_w, body_h)
    {
        draw_bubble(pixmap, scale, font, text, area);
    }
}

/// Dibuja la burbuja de la personalidad: marco, relleno, cola hacia el
/// muñeco y el texto envuelto. Coordenadas ya físicas; `area` es la zona del
/// cuerpo donde la burbuja debe centrarse.
fn draw_bubble(pixmap: &mut Pixmap, scale: f64, font: &Font, text: &str, area: Rect) {
    let (area_x, area_y) = (area.x(), area.y());
    let (area_w, area_h) = (area.width(), area.height());
    let s = scale as f32;
    let pad = (BUBBLE_PAD * scale) as f32;
    let px = (BUBBLE_PX * scale) as f32;
    let inner_w = area_w - 2.0 * pad;
    let line_h = px * 1.45; // interlínea: 15 % de aire para que no se apelotonen

    // Envolver el texto al ancho de la burbuja (palabras completas).
    let mut lines = wrap_text(font, text, px, inner_w);
    // Cuántas líneas caben de verdad: lo que mide el cuerpo menos el relleno.
    // `.max(1)` evita un máximo de 0 líneas en cuerpos minusválidos.
    let max_lines = (((area_h - 2.0 * pad) / line_h).floor() as usize).max(1);
    lines.truncate(max_lines);

    let h = 2.0 * pad + lines.len() as f32 * line_h;
    // Centrada vertical en su zona.
    let x = area_x;
    let y = area_y + (area_h - h) * 0.5;
    let w = area_w;

    // Marco (1 px lógico) y relleno por dentro: dos rect anidados = borde.
    fill(pixmap, x, y, w, h, BUBBLE_EDGE);
    fill(pixmap, x + s, y + s, w - 2.0 * s, h - 2.0 * s, BUBBLE_BG);

    // Cola: triángulo que apunta al muñeco (izquierda). Es un trazado de
    // tiny-skia: mover el «lápiz», dos lados y cerrar; luego relleno.
    let cy = y + h * 0.5;
    let mut tail = PathBuilder::new();
    tail.move_to(x + s, cy);
    tail.line_to(x - (6.0 * scale) as f32, cy - (5.0 * scale) as f32);
    tail.line_to(x - (6.0 * scale) as f32, cy + (5.0 * scale) as f32);
    tail.close();
    if let Some(path) = tail.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(BUBBLE_BG[0], BUBBLE_BG[1], BUBBLE_BG[2], BUBBLE_BG[3]);
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // Texto línea a línea: baseline de cada línea con el mismo centrado
    // óptico del chrome (la línea «cae» en el centro de su tira).
    for (index, line) in lines.iter().enumerate() {
        let line_top = y + pad + index as f32 * line_h;
        let baseline = line_top + line_h * 0.5 + px * 0.35;
        draw_text(pixmap, font, line, x + pad, baseline, px, BUBBLE_TEXT);
    }
}

/// Parte `text` en líneas que caben en `max_w`, cortando por espacios
/// (greedy: cada palabra entra si cabe; si no, salta a la siguiente línea).
///
/// Palabra a hueco: una palabra más larga que `max_w` se queda entera en su
/// línea (puede sobresalir). Con nuestros bancos de frases no ocurre — es
/// KISS a propósito: trocear palabras a mitad de letra (con guiones) es
/// complicación que hoy no duele (YAGNI).
pub fn wrap_text(font: &Font, text: &str, px: f32, max_w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        // Candidata: lo que llevamos + espacio + palabra nueva.
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || measure(font, &candidate, px) <= max_w {
            line = candidate;
        } else {
            // No cabe: la línea actual se cierra y la palabra abre otra.
            lines.push(line);
            line = word.to_string();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Ancho en píxeles de `text` a tamaño `px`, sumando el avance de cada glifo.
fn measure(font: &Font, text: &str, px: f32) -> f32 {
    // `metrics` da el avance SIN rasterizar (no pinta nada, solo mide).
    text.chars()
        .map(|c| font.metrics(c, px).advance_width)
        .sum()
}

/// Escribe `text` con la baseline en `baseline_y` (píxeles físicos, y hacia abajo).
pub(crate) fn draw_text(
    pixmap: &mut Pixmap,
    font: &Font,
    text: &str,
    x: f32,
    baseline_y: f32,
    px: f32,
    color: (u8, u8, u8),
) {
    // El «pen» (cursor de máquina de escribir) avanza carácter a carácter:
    // cada glifo se pinta donde está el pen y después se mueve su ancho.
    let mut pen = x;
    for character in text.chars() {
        // `rasterize` devuelve: métricas (dónde y cómo es el glifo) y un mapa
        // de 0-255 de «cuánta tinta» tiene cada píxel del glifo (borrosito en
        // los bordes = anti-aliasing).
        let (metrics, coverage) = font.rasterize(character, px);
        // El bitmap cuelca de la baseline: `ymin` mide el borde inferior hacia
        // arriba (negativo si el glifo baja de la línea, como las colas de g).
        // Ojo con los ejes: fontdue mide Y hacia ARRIBA como en matemáticas y
        // el pixmap hacia ABAJO como en filas de una imagen. Esta resta invierte
        // ese eje: borde superior = baseline - (altura total del glifo).
        //   Ejemplo 'A' con px=16: ymin ~ 0, height ~ 12 -> top = baseline - 12.
        let top = baseline_y.round() as i32 - (metrics.ymin + metrics.height as i32);
        // `xmin` es cuánto sobresale el glifo a la izquierda de su origen (las
        // itálicas o letras como 'j' tienen margen; casi siempre es 0).
        let left = pen.round() as i32 + metrics.xmin;
        blit_glyph(pixmap, left, top, &metrics, &coverage, color);
        pen += metrics.advance_width; // avanza el pen: la separación entre letras
    }
}

/// Pinta la cobertura del glifo sobre los píxeles ya existentes (src-over).
fn blit_glyph(
    pixmap: &mut Pixmap,
    left: i32,
    top: i32,
    metrics: &Metrics,
    coverage: &[u8],
    color: (u8, u8, u8),
) {
    let (red, green, blue) = color;
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    let data = pixmap.data_mut();

    for row in 0..metrics.height as i32 {
        let y = top + row;
        // El glifo puede sobresalir del lienzo (texto muy pegado al borde):
        // en vez de reventar el índice, se salta esa fila/columna.
        if !(0..height).contains(&y) {
            continue;
        }
        for column in 0..metrics.width as i32 {
            let x = left + column;
            if !(0..width).contains(&x) {
                continue;
            }
            // `coverage` es plano (todos los píxeles seguidos): para entrar en
            // la fila `row` y columna `column` hay que multiplicar. El x4 es
            // porque cada píxel del destino ocupa 4 bytes (R,G,B,A).
            let alpha = u32::from(coverage[row as usize * metrics.width + column as usize]);
            if alpha == 0 {
                continue; // píxel vacío: ni se calcula nada
            }
            // src premultiplicado + dst·(1 - alfa); el píxel de destino ya
            // está premultiplicado, así que se compone sin convertir nada.
            //
            // La formula es una media ponderada: «cuánto del nuevo color y
            // cuánto del viejo». `alpha` es 0-255, asi que /255 es la
            // fraccion. Con alpha=128 sale casi mitad y mitad; con alpha=255,
            // manda el nuevo color del todo (keep=0) y con 0 no se llega aqui.
            //   R_nuevo = (R_tinta x alfa + R_fondo x (255-alfa)) / 255
            let index = (y as usize * width as usize + x as usize) * 4; // fila*ancho+columna, x4 bytes
            let keep = 255 - alpha;
            data[index] =
                (u32::from(red) * alpha / 255 + u32::from(data[index]) * keep / 255) as u8;
            data[index + 1] =
                (u32::from(green) * alpha / 255 + u32::from(data[index + 1]) * keep / 255) as u8;
            data[index + 2] =
                (u32::from(blue) * alpha / 255 + u32::from(data[index + 2]) * keep / 255) as u8;
            // El alfa del destino tambien se mezcla: la hoja de papel «se
            // vuelve» opaca donde cae tinta nueva.
            data[index + 3] = (alpha + u32::from(data[index + 3]) * keep / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::load_font;

    /// Fuente del sistema para las pruebas de medida (si no hay ninguna,
    /// falla aquí y no en la pantalla del dueño).
    fn test_font() -> Font {
        load_font().expect("no se encontró ninguna monoespaciada")
    }

    #[test]
    fn wrap_parte_el_texto_largo() {
        let font = test_font();
        let text = "Hola, esto es una frase bastante larga que no cabe en una linea";
        let lines = wrap_text(&font, text, 11.0, 80.0);
        assert!(lines.len() > 1, "debería partirse en varias líneas");
        // Ninguna línea (salvo palabra-monstruo, que no hay) pasa del ancho.
        for line in &lines {
            assert!(measure(&font, line, 11.0) <= 80.0, "línea ancha: {line}");
        }
    }

    #[test]
    fn wrap_respeta_los_espacios() {
        let font = test_font();
        let lines = wrap_text(&font, "una dos tres", 11.0, 500.0);
        // Si cabe todo, una sola línea con el texto exacto.
        assert_eq!(lines, vec!["una dos tres".to_string()]);
    }

    #[test]
    fn la_barra_de_chrome_es_zona_de_arrastre() {
        // Barra: y entre 10 y 30 (margen 10 + alto 20), dentro del ancho 240.
        assert!(is_drag_zone(120.0, 20.0, 240.0));
        // Justo en los bordes de la barra: cuenta (los bordes incluidos).
        assert!(is_drag_zone(10.0, 10.0, 240.0));
        assert!(is_drag_zone(10.0, 30.0, 240.0));
        // Debajo de la barra: NO arrastra (ahí no hay nada que hacer en M1).
        assert!(!is_drag_zone(120.0, 40.0, 240.0));
        // Fuera del panel (en el margen translúcido): tampoco.
        assert!(!is_drag_zone(4.0, 20.0, 240.0));
    }

    #[test]
    fn la_x_de_la_derecha_es_zona_de_cierre() {
        // La × se pinta en x ≈ 217 (240 − margen 10 − 13) dentro de la barra:
        // ahí el clic cierra.
        assert!(is_close_zone(220.0, 20.0, 240.0));
        // Los bordes de la zona cuentan.
        assert!(is_close_zone(208.0, 10.0, 240.0));
        assert!(is_close_zone(230.0, 30.0, 240.0));
        // A la izquierda de la zona: no cierra (ahí es arrastre o nada).
        assert!(!is_close_zone(200.0, 20.0, 240.0));
        // Dentro de la zona pero fuera de la barra (abajo): tampoco.
        assert!(!is_close_zone(220.0, 40.0, 240.0));
        // El texto del prompt vive en la izquierda: no debe solaparse.
        assert!(!is_close_zone(60.0, 20.0, 240.0));
    }
}
