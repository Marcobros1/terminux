// Revisa la entrega de un worker antes de que el coordinador presente su PR.
// Solo Rust: una prueba es una función declarada con #[test] o #[tokio::test].
// Compara las pruebas de la base (las que git tiene en el merge-base, incluidos los
// ficheros borrados en la entrega) con las de la entrega (las que hay en disco, sin
// commitear o sin rastrear todavía). Falla si falta alguna prueba de la base o si
// alguna pasa a estar ignorada; mover, renombrar o añadir pruebas no es problema.
// Uso: node revisar-tests.mjs <worktree> [--base <ref>]
//   Compara el worktree con el base de fusión de --base (por defecto origin/main).
// Sale con 1 cuando encuentra pruebas borradas o desactivadas; con 0 en cualquier
// otro caso.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const args = process.argv.slice(2);

// El valor que sigue a una opción (el par "--base origin/main", por ejemplo);
// undefined si la opción no está
const option = (name) => {
  const index = args.indexOf(name);
  return index >= 0 ? args[index + 1] : undefined;
};

// El worktree a revisar es el primer argumento que no sea una opción
const tree = args[0] && !args[0].startsWith("--") ? resolve(args[0]) : undefined;
if (!tree || !existsSync(join(tree, ".git"))) {
  console.error("Usage: node revisar-tests.mjs <worktree> [--base <ref>]");
  process.exit(1);
}

// git se ejecuta dentro del worktree revisado; tryGit devuelve "" si el comando falla
const git = (...gitArgs) => execFileSync("git", ["-C", tree, ...gitArgs], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
const tryGit = (...gitArgs) => {
  try {
    return git(...gitArgs).trim();
  } catch {
    return "";
  }
};

// La referencia contra la que comparar: --base si se pide, y si no origin/main
// cuando existe (es el caso normal) o main
const baseRef = option("--base") ?? (tryGit("rev-parse", "--verify", "origin/main") ? "origin/main" : "main");
const base = tryGit("merge-base", "HEAD", baseRef);
if (!base) {
  console.error(`Base ${baseRef} not found in ${tree}.`);
  process.exit(1);
}

// Cómo se declara una prueba y cómo se desactiva: #[test] o #[tokio::test] abren la
// prueba, y un #[ignore] del mismo bloque la deja fuera de la ejecución sin borrarla
const TEST_ATTR = /^\s*#\[\s*(?:tokio::)?test\b/;
const IGNORE_ATTR = /^\s*#\[\s*ignore\b/;
const OTRO_ATTR = /^\s*#\[/;
const FN_LINE = /^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)\s*\(/;

// Las pruebas de un fichero Rust, leídas de todo su texto (no de un diff): el atributo
// de prueba recuerda hasta que llega la línea del fn. Comentarios y otros atributos no
// rompen el par; cualquier otra línea sí, así que un #[ignore] fuera de un #[test] no
// llega a contar y un #[test] huérfano no consume un fn que no es suyo
const pruebasDeFichero = (texto, fichero) => {
  const pruebas = [];
  let pendiente = false; // #[test] o #[tokio::test] visto; el fn debe llegar luego
  let ignorada = false; // #[ignore] visto en el mismo bloque de atributos
  for (const linea of texto.split("\n")) {
    if (TEST_ATTR.test(linea)) {
      pendiente = true;
      continue;
    }
    if (IGNORE_ATTR.test(linea)) {
      ignorada = true;
      continue;
    }
    if (OTRO_ATTR.test(linea) || linea.trim().startsWith("//")) continue;
    const fn = linea.match(FN_LINE);
    if (fn && pendiente) pruebas.push({ name: fn[1], file: fichero, ignorada });
    pendiente = false;
    ignorada = false;
  }
  return pruebas;
};

// Las líneas de una salida de git, una por línea y sin las vacías
const lineas = (texto) => texto.split("\n").filter(Boolean);

// Los .rs de la base: git los lista todos, incluidos los borrados en la entrega, así
// que sus pruebas se pueden comparar aunque el fichero ya no esté en disco
const rutasBase = lineas(git("ls-tree", "-r", "--name-only", base)).filter((ruta) => ruta.endsWith(".rs"));

// Los .rs de la entrega: los del árbol de HEAD, los del índice (un fichero nuevo ya
// preparado para el commit) y los sin rastrear. Un fichero rastreado que desapareció
// del disco sin commitear se lee como vacío: sus pruebas cuentan como borradas
const rutasEntrega = [...new Set([
  ...lineas(git("ls-tree", "-r", "--name-only", "HEAD")),
  ...lineas(tryGit("ls-files")),
  ...lineas(tryGit("ls-files", "--others", "--exclude-standard")),
])].filter((ruta) => ruta.endsWith(".rs"));

const pruebasBase = [];
for (const ruta of rutasBase) pruebasBase.push(...pruebasDeFichero(git("show", `${base}:${ruta}`), ruta));
const pruebasEntrega = [];
for (const ruta of rutasEntrega) {
  const completo = join(tree, ruta);
  pruebasEntrega.push(...pruebasDeFichero(existsSync(completo) ? readFileSync(completo, "utf8") : "", ruta));
}

// --- Comparación ---

// Se comparan por nombre, no por nombre+fichero: mover una prueba de fichero no la
// borra; renombrarla sí deja fuera a la prueba vieja y por eso se señala
const enEntrega = new Map(pruebasEntrega.map((prueba) => [prueba.name, prueba]));
const problems = [];
for (const prueba of pruebasBase) {
  const actual = enEntrega.get(prueba.name);
  if (!actual) problems.push(`Existing test deleted: "${prueba.name}" (${prueba.file})`);
  else if (!prueba.ignorada && actual.ignorada) problems.push(`Disabled test with #[ignore]: "${prueba.name}" (${actual.file})`);
}

// Un fichero de la base cuyas pruebas desaparecieron todas es problema propio, aunque
// el fichero siga en disco sin ningún marcador de prueba: es justo el caso que el
// revisor anterior no veía, porque decidía si un .rs tenía pruebas mirando cómo había
// quedado y, si no quedaba ninguna, lo saltaba
const basePorFichero = new Map();
for (const prueba of pruebasBase) {
  if (!basePorFichero.has(prueba.file)) basePorFichero.set(prueba.file, []);
  basePorFichero.get(prueba.file).push(prueba);
}
for (const [fichero, pruebas] of basePorFichero) {
  if (pruebas.every((prueba) => !enEntrega.has(prueba.name))) problems.push(`All tests removed from file: ${fichero}`);
}

// --- Salida ---

console.log(`Delivery in ${tree}`);
console.log(`Base: ${baseRef} (${base.slice(0, 7)}); ${pruebasBase.length} test(s) in base, ${pruebasEntrega.length} in the delivery.`);
for (const problem of problems) console.log(`✗ ${problem}`);
if (!problems.length) console.log("✓ No test was deleted or disabled.");
process.exit(problems.length ? 1 : 0);