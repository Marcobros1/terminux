//! El muñeco: máquina de estados + dibujo procedural (cero imágenes).
//!
//! `Pet` guarda el estado y el tiempo; `visual()` lo traduce a lo que toca
//! pintar EN CADA FOTOGRAMA, de forma que la firma solo cambia cuando cambian
//! píxeles de verdad (el bucle de 30 fps evalúa muchas veces y pinta poquitas).
//! M1 lo mueve a idle/durmiendo; escribiendo y pensando los activará M2/M3 con
//! lo que observen (la transición ya está escrita y probada).

use fontdue::Font;
use tiny_skia::Pixmap;

use crate::draw::{draw_text, fill};

/// Estados del muñeco. `Copy` = se pasa por valor (es un enum de 4 variantes,
/// más barato que prestarlo).
///
/// `Writing` y `Thinking` aún no se construyen desde la app: los activará el
/// observador en M2/M3. Existen ya porque su DIBUJO está escrito y probado
/// (el estado y su pinta no se separan); el `allow` es solo para que clippy
/// no los dé de muertos mientras nadie los construye.
#[allow(dead_code)] // M2/M3 construirán Writing y Thinking al observar
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PetState {
    /// Reposo: mirada fija con parpadeo lento.
    Idle,
    /// Tecleando (lo usará M2/M3): parpadeo rápido, como concentrado.
    Writing,
    /// Pensando (lo usará M3): mirada hacia arriba y antena encendida.
    Thinking,
    /// Dormido tras un rato sin actividad: ojos cerrados y «z» flotando.
    Sleeping,
}

/// Lo que hay que pintar en este fotograma: estado + fase binaria.
///
/// La fase es `true`/`false` (no un tiempo) a propósito: así dos fotogramas
/// seguidos con la misma fase son IDÉNTICOS y el `Scene` no cambia -> no se
/// repinta. Si guardáramos los milisegundos, cambiaría en cada evaluación y
/// volveríamos a pintar 30 veces por segundo (el error de CPU de M0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PetVisual {
    /// Estado del que viene.
    pub state: PetState,
    /// Mitad del ciclo de animación: parpadeo, tecleo, «z»… (según estado).
    pub phase: bool,
}

/// Milisegundos de parpadeo lento: ojos abiertos casi siempre, cerrados un
/// instante cada 3 s (un humano parpadea ~15 veces/min; esto es más lento
/// para que se note y no parezque un fallo).
const BLINK_MS: u64 = 3_000;
/// Duración del parpadeo, en la ventana anterior.
const BLINK_DUR_MS: u64 = 150;
/// Cadencia del tecleo (Writing): alterna cada 400 ms.
const TYPE_MS: u64 = 800;
/// Cadencia del «z» flotando (Sleeping).
const ZZZ_MS: u64 = 700;
/// Sin actividad durante este tiempo -> se duerme.
const SLEEP_AFTER: std::time::Duration = std::time::Duration::from_secs(300);

/// El muñeco y su reloj interno.
pub struct Pet {
    /// Momento de arranque: de él cuelga el parpadeo (patrón fijo, sin RNG).
    born: std::time::Instant,
    /// Última interacción del usuario (clic, arrastre, arranque).
    last_interaction: std::time::Instant,
    /// Estado actual.
    state: PetState,
}

impl Pet {
    /// Crea el muñeco en reposo, recién «nacido».
    pub fn new(now: std::time::Instant) -> Self {
        Self {
            born: now,
            last_interaction: now,
            state: PetState::Idle,
        }
    }

    /// Cambia de estado (lo usará M2/M3 al observar) y reinicia su reloj.
    #[allow(dead_code)] // sin observador aún: solo lo prueban los tests
    pub fn set_state(&mut self, state: PetState, now: std::time::Instant) {
        self.state = state;
        self.last_interaction = now;
    }

    /// El usuario tocó algo (clic o arrastre): despierta si dormía.
    pub fn poke(&mut self, now: std::time::Instant) {
        self.last_interaction = now;
        if self.state == PetState::Sleeping {
            self.state = PetState::Idle;
        }
    }

    /// Revisa si ha pasado demasiado tiempo sin actividad -> se duerme.
    /// Se llama en cada evaluación del bucle; solo escribe si toca cambiar.
    pub fn auto_sleep(&mut self, now: std::time::Instant) {
        if self.state != PetState::Sleeping
            && now.duration_since(self.last_interaction) >= SLEEP_AFTER
        {
            self.state = PetState::Sleeping;
        }
    }

    /// Estado actual (para pruebas y diagnóstico).
    #[allow(dead_code)] // sin observador aún: solo lo prueban los tests
    pub fn state(&self) -> PetState {
        self.state
    }

    /// Qué pintar ahora: estado + fase de animación calculada con `now`.
    /// `now` es parámetro (no `Instant::now()` dentro) para poder probar la
    /// animación con tiempos inventados sin esperar en un `sleep`.
    pub fn visual(&self, now: std::time::Instant) -> PetVisual {
        // Milisegundos desde el arranque hasta `now`: la base de todos los
        // ciclos. El resto (`%`) con la cadencia del estado recorre su bucle.
        let ms = now.duration_since(self.born).as_millis() as u64;
        let phase = match self.state {
            // Parpadeo: fase true = ojos CERRADOS durante 150 ms de cada 3 s.
            PetState::Idle => ms % BLINK_MS < BLINK_DUR_MS,
            // Tecleo: alterna cada 400 ms (dos fases de igual duración).
            PetState::Writing => ms % TYPE_MS < TYPE_MS / 2,
            // Pensar: la antena late cada 400 ms.
            PetState::Thinking => ms % TYPE_MS < TYPE_MS / 2,
            // Dormir: el «z» sube y baja.
            PetState::Sleeping => ms % ZZZ_MS < ZZZ_MS / 2,
        };
        PetVisual {
            state: self.state,
            phase,
        }
    }
}

// ── Dibujo ────────────────────────────────────────────────────────────────
//
// Todo en píxeles LÓGICOS; `fill`/`draw_text` multiplican por la escala.
// Caja del muñeco: 44 de ancho × 48 de alto (antena + cuerpo + patas).

/// Ancho lógico de la caja del muñeco.
const W: f32 = 44.0;
/// Alto lógico de la caja del muñeco.
const H: f32 = 48.0;

/// Paleta (misma familia que el panel: oscuros + verde fosforito).
const BODY: [u8; 4] = [36, 40, 52, 255];
const SCREEN: [u8; 4] = [12, 14, 18, 255];
const EYE_OPEN: [u8; 4] = [134, 232, 164, 255];
/// El mismo verde de los ojos pero como color SIN alfa, que es lo que pide
/// `draw_text` (la letra se pinta con src-over, no como relleno).
const EYE_RGB: (u8, u8, u8) = (134, 232, 164);
const EYE_CLOSED: [u8; 4] = [86, 132, 106, 255];
const MOUTH: [u8; 4] = [58, 66, 78, 255];
const LIMBS: [u8; 4] = [50, 56, 70, 255];
const ANTENNA_DIM: [u8; 4] = [70, 80, 95, 255];

/// Dibuja el muñeco con la esquina superior izquierda en `origin`
/// (píxeles físicos ya multiplicados por la escala).
pub fn draw(
    pixmap: &mut Pixmap,
    scale: f64,
    origin: (f32, f32),
    visual: PetVisual,
    font: Option<&Font>,
) {
    let (ox, oy) = origin;
    // Helper local: rectángulo en coordenadas LÓGICAS relativas al muñeco.
    // Cada rect son 3 líneas de tiny-skia; con este helper, 1.
    let mut box_at = |lx: f32, ly: f32, w: f32, h: f32, color: [u8; 4]| {
        fill(
            pixmap,
            ox + lx * scale as f32,
            oy + ly * scale as f32,
            w * scale as f32,
            h * scale as f32,
            color,
        );
    };

    // Antena: tallo + punto. El punto late en verde solo cuando piensa.
    box_at(21.0, 6.0, 2.0, 6.0, LIMBS);
    let antenna = if visual.state == PetState::Thinking && visual.phase {
        EYE_OPEN
    } else {
        ANTENNA_DIM
    };
    box_at(19.0, 1.0, 6.0, 5.0, antenna);

    // Cuerpo (pared del terminal) y pantalla (la cara).
    box_at(4.0, 10.0, 36.0, 28.0, BODY);
    box_at(8.0, 14.0, 28.0, 20.0, SCREEN);

    // Ojos según estado:
    //  · Idle/Sleeping -> cuadrados abiertos o barras cerradas (parpadeo);
    //  · Writing -> barras verticales tipo cursor (mirada de tecleo);
    //  · Thinking -> cuadrados mirando ARRIBA (1 px más arriba).
    let closed = matches!(
        (visual.state, visual.phase),
        (PetState::Idle, true) | (PetState::Sleeping, _)
    );
    match visual.state {
        PetState::Writing => {
            box_at(14.0, 19.0, 3.0, 7.0, EYE_OPEN);
            box_at(27.0, 19.0, 3.0, 7.0, EYE_OPEN);
        }
        _ if closed => {
            box_at(13.0, 23.0, 6.0, 2.0, EYE_CLOSED);
            box_at(25.0, 23.0, 6.0, 2.0, EYE_CLOSED);
        }
        _ => {
            let lift = if visual.state == PetState::Thinking {
                2.0
            } else {
                0.0
            };
            box_at(13.0, 20.0 - lift, 6.0, 5.0, EYE_OPEN);
            box_at(25.0, 20.0 - lift, 6.0, 5.0, EYE_OPEN);
        }
    }

    // Boca fija: un trazo bajo los ojos para que lea como cara.
    box_at(17.0, 29.0, 10.0, 2.0, MOUTH);

    // Patas.
    box_at(9.0, 38.0, 7.0, 4.0, LIMBS);
    box_at(28.0, 38.0, 7.0, 4.0, LIMBS);

    // La «z» del sueño: una letra pequeña que flota arriba a la derecha.
    // Sin fuente no hay letra (se ve igual el estado: ojos cerrados).
    if visual.state == PetState::Sleeping
        && let Some(font) = font
    {
        // La fase sube/baja la z un par de píxeles: efecto de flotar.
        let lift = if visual.phase { 2.0 } else { 0.0 };
        let z_px = 10.0 * scale as f32;
        draw_text(
            pixmap,
            font,
            "z",
            ox + 34.0 * scale as f32,
            oy + (8.0 - lift) * scale as f32,
            z_px,
            EYE_RGB,
        );
    }
}

/// Ancho lógico de la caja (lo usa el layout de `draw.rs` para colocarlo).
pub fn box_width() -> f32 {
    W
}

/// Alto lógico de la caja (lo usa el layout de `draw.rs` para centrarlo).
pub fn box_height() -> f32 {
    H
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn arranca_en_idle() {
        let now = std::time::Instant::now();
        let pet = Pet::new(now);
        assert_eq!(pet.state(), PetState::Idle);
    }

    #[test]
    fn parpadea_con_patron_fijo() {
        let born = std::time::Instant::now();
        let pet = Pet::new(born);
        // Justo antes de los 3 s: ojos abiertos (fase false).
        assert!(!pet.visual(born + Duration::from_millis(2_999)).phase);
        // A los 3.050 ms: dentro de la ventana de 150 ms -> ojos cerrados.
        assert!(pet.visual(born + Duration::from_millis(3_050)).phase);
        // A los 3.500 ms: pasó el parpadeo -> abiertos otra vez.
        assert!(!pet.visual(born + Duration::from_millis(3_500)).phase);
    }

    #[test]
    fn se_duerme_sin_actividad_y_despierta_al_tocar() {
        let now = std::time::Instant::now();
        let mut pet = Pet::new(now);
        // A los 4 minutos sigue despierto.
        pet.auto_sleep(now + Duration::from_secs(240));
        assert_eq!(pet.state(), PetState::Idle);
        // A los 6 minutos, ya no.
        pet.auto_sleep(now + Duration::from_secs(360));
        assert_eq!(pet.state(), PetState::Sleeping);
        // Un clic lo devuelve a la vida.
        pet.poke(now + Duration::from_secs(400));
        assert_eq!(pet.state(), PetState::Idle);
    }

    #[test]
    fn transiciones_de_estado() {
        let now = std::time::Instant::now();
        let mut pet = Pet::new(now);
        pet.set_state(PetState::Writing, now);
        assert_eq!(pet.state(), PetState::Writing);
        pet.set_state(PetState::Thinking, now);
        assert_eq!(pet.state(), PetState::Thinking);
    }
}
