//! Máquina de estados y dibujo ASCII del búho, sin imágenes externas.
//!
//! `Pet` conserva el estado y sus relojes. `visual()` devuelve solo la fase que
//! puede cambiar los píxeles, para que `Scene` evite repintados innecesarios.
//! Los estados `Writing` y `Thinking` quedan preparados para M2/M3.

use fontdue::Font;
use tiny_skia::Pixmap;

use crate::draw::draw_text;

/// Estados visuales del búho y de la actividad que representa.
///
/// `Copy` permite incluir el estado en la firma de escena sin moverlo.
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
/// Sin actividad durante un minuto -> se duerme.
const SLEEP_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// El búho y los relojes que gobiernan sus estados.
pub struct Pet {
    /// Momento de arranque: de él cuelga el parpadeo (patrón fijo, sin RNG).
    born: std::time::Instant,
    /// Última interacción del usuario (clic, arrastre, arranque).
    last_interaction: std::time::Instant,
    /// Estado actual.
    state: PetState,
}

impl Pet {
    /// Crea el búho en reposo y empieza sus relojes de actividad.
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

// Dibujo del búho ASCII.
//
// El cuerpo ya no se compone de rectángulos: es el búho ASCII elegido para
// Terminux. Cada carácter se dibuja con la fuente monoespaciada del sistema,
// por eso el diseño sigue siendo texto legible y no un asset externo.

/// Ancho lógico de la caja del búho.
const W: f32 = 48.0;
/// Alto lógico de la caja del búho (incluye espacio para la `z`).
const H: f32 = 58.0;
/// Tamaño lógico de cada carácter del búho.
const OWL_PX: f32 = 12.0;
/// Verde de terminal para la cara y sus estados activos.
const OWL_GREEN: (u8, u8, u8) = (134, 232, 164);
/// Gris tenue para los ojos cerrados del búho dormido o parpadeando.
const OWL_SLEEP: (u8, u8, u8) = (110, 150, 124);

/// Dibuja el búho ASCII con la esquina superior izquierda en `origin`.
///
/// La plantilla permanece fija; el estado solo cambia los ojos y las señales
/// `z` o `?`, para que la identidad del personaje no cambie al animarlo.
pub fn draw(
    pixmap: &mut Pixmap,
    scale: f64,
    origin: (f32, f32),
    visual: PetVisual,
    font: Option<&Font>,
) {
    let Some(font) = font else {
        return;
    };

    let s = scale as f32;
    let px = OWL_PX * s;
    let (ox, oy) = origin;
    let blinking = visual.state == PetState::Idle && visual.phase;
    let eyes = if visual.state == PetState::Sleeping || blinking {
        "-,-"
    } else if visual.state == PetState::Writing {
        "|,|"
    } else if visual.state == PetState::Thinking {
        "o,o"
    } else {
        "O,O"
    };
    let color = if visual.state == PetState::Sleeping || blinking {
        OWL_SLEEP
    } else {
        OWL_GREEN
    };
    let lines = [" ,_,", &format!("({eyes})"), "(   )", " \" \""];

    // El avance de una fuente monoespaciada mantiene las cuatro líneas
    // alineadas; no usamos rectángulos ni una imagen para construir el búho.
    for (row, line) in lines.iter().enumerate() {
        let baseline = oy + (row as f32 + 1.0) * px;
        draw_text(pixmap, font, line, ox, baseline, px, color);
    }

    if visual.state == PetState::Sleeping {
        // La fase mueve la z entre dos alturas, igual que el diseño original.
        let lift = if visual.phase { 2.0 } else { 0.0 };
        draw_text(
            pixmap,
            font,
            "z",
            ox + 34.0 * s,
            oy + (10.0 - lift) * s,
            10.0 * s,
            OWL_GREEN,
        );
    } else if visual.state == PetState::Thinking {
        draw_text(
            pixmap,
            font,
            "?",
            ox + 38.0 * s,
            oy + 14.0 * s,
            px,
            OWL_GREEN,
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
        // Justo antes del minuto sigue despierto.
        pet.auto_sleep(now + Duration::from_secs(59));
        assert_eq!(pet.state(), PetState::Idle);
        // Al cumplir el minuto, se duerme.
        pet.auto_sleep(now + Duration::from_secs(60));
        assert_eq!(pet.state(), PetState::Sleeping);
        // Un clic lo devuelve a la vida.
        pet.poke(now + Duration::from_secs(61));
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
