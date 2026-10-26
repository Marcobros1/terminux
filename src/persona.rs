//! Personalidad local: banco de frases por momento con rotación anti-repetición.
//!
//! Este módulo ES el trato §0.1 hecho código: cercano y honesto, celebración
//! proporcional, fallo normalizado + siguiente paso pequeño. **Funciona sin
//! red** — es la capa que manda cuando no hay cerebro (offline-first).
//!
//! Los textos son materia prima de F6 (personalidad completa); aquí están los
//! primeros. Reglas al escribir frases (§0.1):
//!   · jamás motivacional genérica ("¡tú puedes con todo!");
//!   · esperanza realista, no positividad de postal;
//!   · no finge sentimientos ni promete lo que no puede.

/// Momento para el que hay frases. Nombre distinto de `WindowEvent` (winit)
/// para que en `app.rs` no haya que desambiguar.
///
/// `Failure` y `Progress` aún no se construyen desde la app: los disparará el
/// observador de builds/tests en M2. El banco y su rotación ya están
/// escritos y probados; el `allow` es solo para que clippy no los dé de
/// muertos mientras nadie los construye.
#[allow(dead_code)] // M2 construirá Failure/Progress al observar
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moment {
    /// Al arrancar (y en M3, saludos puntuales).
    Greeting,
    /// Build/test rojo o bug: normalizar + micro-paso concreto.
    Failure,
    /// Avance real (test verde, fichero avanzado): celebrar sin teatro.
    Progress,
}

/// Banco de frases: cada banco es una lista fija; la rotación va por evento.
///
/// Diseño a propósito: **sin estado compartido entre eventos** — que hables
/// de un fallo no cambia cuánto llevas saludando. Así una frase no "gana"
/// por arrastrar a las demás.
pub struct Persona {
    /// Índice del saludo actual (0 = primera vez).
    greeting: usize,
    /// Índice del fallo actual.
    failure: usize,
    /// Índice del avance actual.
    progress: usize,
}

/// Saludos — cercanos, breves, sin agobiar (§0.1: lee el momento).
const GREETINGS: &[&str] = &[
    "Hola. Aquí andamos, listos para lo que toque.",
    "¡Hola! Cuando quieras, empezamos.",
    "Por aquí ando. ¿Cómo vamos hoy?",
];

/// Fallos — normalizan sin banalizar y empujan al siguiente paso concreto.
const FAILURES: &[&str] = &[
    "Esto le pasa a todos. Mira el primer error y vamos por ahí.",
    "Tranquilo, un fallo más no es nada. ¿Atacamos al primero?",
    "Se ha roto algo, pero está localizado: el primer error suele ser el hilo.",
];

/// Avances — celebración proporcional y concreta, sin teatro.
const PROGRESSES: &[&str] = &[
    "Eso es: avanza.",
    "Bien, un paso más.",
    "Anotado. Seguimos.",
];

impl Persona {
    /// Crea la persona con todas las rotaciones al principio.
    pub fn new() -> Self {
        Self {
            greeting: 0,
            failure: 0,
            progress: 0,
        }
    }

    /// Punto de partida de la rotación de saludos (leído de `state.json` al
    /// arrancar, para no repetir el primero en cada proceso nuevo).
    pub fn seed_greeting(&mut self, index: usize) {
        self.greeting = index;
    }

    /// Índice ACTUAL de la rotación de saludos: es el que se guarda al
    /// cerrar, y apunta a la frase que se dirá en el próximo arranque.
    pub fn greeting_index(&self) -> usize {
        self.greeting
    }

    /// Frase para `moment`, avanzando su rotación.
    ///
    /// La rotación es un contador que sube siempre: al llegar al final del
    /// banco vuelve a 0 (`% len`). Como los bancos tienen 2+ frases, la
    /// siguiente NUNCA es la misma que acabas de decir — anti-repetición
    /// gratis, sin memoria de "cuáles se han usado ya".
    pub fn phrase(&mut self, moment: Moment) -> &'static str {
        match moment {
            Moment::Greeting => next(GREETINGS, &mut self.greeting),
            Moment::Failure => next(FAILURES, &mut self.failure),
            Moment::Progress => next(PROGRESSES, &mut self.progress),
        }
    }
}

// clippy pide `Default` cuando existe `new()` sin argumentos.
impl Default for Persona {
    fn default() -> Self {
        Self::new()
    }
}

/// Devuelve la frase `*slot` del banco y deja el slot apuntando a la siguiente.
///
/// `&'static [&'static str]` a propósito: los bancos son constantes que viven
/// para siempre, y devolver `&'static str` deja a `Persona` libre de
/// lifetime's — se puede guardar en `App` sin traerse el préstamo.
fn next(bank: &'static [&'static str], slot: &mut usize) -> &'static str {
    let phrase = bank[*slot % bank.len()];
    *slot += 1;
    phrase
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nunca_repite_la_misma_dos_veces_seguidas() {
        let mut persona = Persona::new();
        // Recorremos varios ciclos completos de cada banco: en NINGÚN par
        // consecutivo debe salir la misma frase (los bancos tienen >1).
        for _ in 0..10 {
            for moment in [Moment::Greeting, Moment::Failure, Moment::Progress] {
                let first = persona.phrase(moment);
                let second = persona.phrase(moment);
                assert_ne!(first, second, "frase repetida en {moment:?}");
            }
        }
    }

    #[test]
    fn todos_los_eventos_tienen_frase() {
        let mut persona = Persona::new();
        assert!(!persona.phrase(Moment::Greeting).is_empty());
        assert!(!persona.phrase(Moment::Failure).is_empty());
        assert!(!persona.phrase(Moment::Progress).is_empty());
    }

    #[test]
    fn al_dar_la_vuelta_vuelve_a_la_primera() {
        let mut persona = Persona::new();
        let n = GREETINGS.len();
        // n frases -> la (n+1)-ª es la primera otra vez (rotación cíclica).
        for _ in 0..n {
            persona.phrase(Moment::Greeting);
        }
        assert_eq!(
            persona.phrase(Moment::Greeting),
            GREETINGS[0],
            "la rotación debe volver a empezar"
        );
    }
}
