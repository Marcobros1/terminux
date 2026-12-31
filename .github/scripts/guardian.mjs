// Guardián: bloquea los ficheros que no deben llegar nunca al repo. Lo instala la skill setup-proyecto.
// Se ejecuta sobre los ficheros que git rastrea o está a punto de commitear;
// las reglas viven en .github/guardian.json.
// Uso: node .github/scripts/guardian.mjs          (sale con 1 si hay algún problema)
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";

// GUARDIAN_CONFIG permite a la skill de setup probar las reglas en un repo
// antes de commitear la configuración
const CONFIG_FILE = process.env.GUARDIAN_CONFIG ?? ".github/guardian.json";
const config = existsSync(CONFIG_FILE) ? JSON.parse(readFileSync(CONFIG_FILE, "utf8")) : {};
const maxMb = config.maxMb ?? 2;

// Convierte un glob como "*.brstm" o "private/**" en una expresión regular sobre la ruta
// del repo, sin distinguir mayúsculas. El marcador \u0000 mantiene "**" separado de
// "*" simple mientras se hace la conversión por pasos.
const globToRegex = (glob) => {
  const pattern = glob
    .replace(/[.+^${}()|[\]\\]/g, "\\$&") // escapa los caracteres especiales de las regex
    .replace(/\*\*\/?/g, "\u0000") // "**" y "**/" pasan a ser un marcador
    .replace(/\*/g, "[^/]*") // "*" casa todo lo que no sea "/"
    .replace(/\?/g, "[^/]") // "?" casa un carácter salvo "/"
    .replace(/\u0000/g, ".*"); // el marcador pasa a casa cualquier cosa
  return new RegExp(`(^|/)${pattern}$`, "i");
};

// Las reglas de la configuración más los ficheros que nunca se permiten,
// que además del glob llevan su regex ya compilada
const forbiddenFiles = [...(config.forbiddenFiles ?? []), "nul", "*.nul"].map((glob) => ({ glob, regex: globToRegex(glob) }));
const forbiddenText = (config.forbiddenText ?? []).map(({ pattern, why }) => ({ regex: new RegExp(pattern), why }));
const allowLarge = (config.allowLarge ?? []).map(globToRegex);

// Ejecuta un comando de git en este repo y devuelve su salida como texto
const git = (...args) => execFileSync("git", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });

// Ficheros que git rastrea, más los ya preparados para commitear, sin duplicados
const trackedFiles = () => {
  const fromIndex = git("ls-files").split("\n");
  const fromStaging = git("diff", "--cached", "--name-only", "--diff-filter=AM").split("\n");
  return [...new Set([...fromIndex, ...fromStaging])].filter(Boolean);
};

// Ficheros que git considera binarios por el atributo "binary"; solo se
// consultan los primeros 5000 para no pasar de un comando de git descomunal
const binaryFiles = (files) => {
  if (!files.length) return new Set();
  const output = git("check-attr", "binary", "--", ...files.slice(0, 5000));
  const marked = output.split("\n").filter((line) => line.endsWith(": binary: set"));
  return new Set(marked.map((line) => line.slice(0, line.indexOf(": binary:"))));
};

// Finales de línea tal y como git los guarda (i/crlf), no como están en disco:
// en Windows la copia de trabajo puede mostrar CRLF en ficheros que en el repo son LF
const crlfFiles = () => {
  const listed = git("ls-files", "--eol").split("\n").filter((line) => /^i\/crlf\b/.test(line));
  return new Set(listed.map((line) => line.slice(line.indexOf("\t") + 1)));
};

// --- Las comprobaciones: cada una devuelve el mensaje del problema, o null si el fichero está bien ---

// Una ruta que empieza por una unidad o por la carpeta de un usuario es una copia
// que un agente hizo por error (pagina-personal, 09/12/2026)
const personalPathProblem = (path) =>
  /^(c|C)\/Users\/|^[A-Za-z]:\/|^Users\/[^/]+\/(Desktop|AppData)/.test(path)
    ? `Local computer path committed by mistake: ${path}`
    : null;

const forbiddenFileProblem = (path) => {
  const match = forbiddenFiles.find(({ regex }) => regex.test(path));
  return match ? `Forbidden file (${match.glob}): ${path}` : null;
};

const sizeProblem = (path, size) => {
  const isTooLarge = size > maxMb * 1024 * 1024 && !allowLarge.some((regex) => regex.test(path));
  return isTooLarge ? `Larger than ${maxMb} MB (${(size / 1024 / 1024).toFixed(1)} MB): ${path}` : null;
};

// .bat y .cmd se excusan: en Windows necesitan CRLF para funcionar bien
const crlfProblem = (path, crlf) =>
  crlf.has(path) && !/\.(bat|cmd)$/i.test(path)
    ? `CRLF line endings stored in git (the repo uses LF; fix with git add --renormalize .): ${path}`
    : null;

// Cada regla de contenido prohibido avisa por su cuenta, con su "why" de la configuración,
// en el orden en que las reglas aparecen allí
const forbiddenTextProblems = (path, text) =>
  forbiddenText.filter(({ regex }) => regex.test(text)).map(({ why }) => `${why}: ${path}`);

// --- Bucle principal: reúne los ficheros y aplica todas las comprobaciones a cada uno ---

const files = trackedFiles();
const binary = binaryFiles(files);
const crlf = crlfFiles();

const problems = [];
for (const path of files) {
  if (!existsSync(path)) continue;
  const size = statSync(path).size;

  for (const problem of [personalPathProblem(path), forbiddenFileProblem(path), sizeProblem(path, size)]) {
    if (problem) problems.push(problem);
  }

  // Los binarios (o los ficheros enormes) no se leen como texto: las comprobaciones
  // de finales de línea y de contenido no aplican
  if (binary.has(path) || size > 5 * 1024 * 1024) continue;
  const buffer = readFileSync(path);
  if (buffer.includes(0)) continue; // binario sin atributo
  const text = buffer.toString("utf8");

  const crlfMessage = crlfProblem(path, crlf);
  if (crlfMessage) problems.push(crlfMessage);
  problems.push(...forbiddenTextProblems(path, text));
}

if (problems.length) {
  console.error(problems.map((problem) => `✗ ${problem}`).join("\n"));
  console.error(`\n✗ Guardian: ${problems.length} problem(s) in ${files.length} files. Settings: ${CONFIG_FILE}`);
  process.exit(1);
}
console.log(`✓ Guardian: ${files.length} files checked, no problems.`);
