// Guardian: blocks files that must never reach the repo. Installed by the setup-proyecto skill.
// Runs on the files git tracks or is about to commit; configured in .github/guardian.json.
// Usage: node .github/scripts/guardian.mjs          (exit 1 if something is wrong)
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";

// GUARDIAN_CONFIG lets the setup skill preview the rules on a repo before the config is committed
const CONFIG_FILE = process.env.GUARDIAN_CONFIG ?? ".github/guardian.json";
const config = existsSync(CONFIG_FILE) ? JSON.parse(readFileSync(CONFIG_FILE, "utf8")) : {};
const maxMb = config.maxMb ?? 2;
// Globs like "*.brstm" or "private/**" -> regular expressions over the repo path
const globToRegex = (glob) => new RegExp(`(^|/)${glob.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*\*\/?/g, "\u0000").replace(/\*/g, "[^/]*").replace(/\?/g, "[^/]").replace(/\u0000/g, ".*")}$`, "i");
const forbiddenFiles = [...(config.forbiddenFiles ?? []), "nul", "*.nul"].map((glob) => ({ glob, regex: globToRegex(glob) }));
const forbiddenText = (config.forbiddenText ?? []).map(({ pattern, why }) => ({ regex: new RegExp(pattern), why }));
const allowLarge = (config.allowLarge ?? []).map(globToRegex);

const git = (...args) => execFileSync("git", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
const files = [...new Set([...git("ls-files").split("\n"), ...git("diff", "--cached", "--name-only", "--diff-filter=AM").split("\n")])].filter(Boolean);
const binaryAttr = (() => {
  const out = files.length ? git("check-attr", "binary", "--", ...files.slice(0, 5000)) : "";
  return new Set(out.split("\n").filter((line) => line.endsWith(": binary: set")).map((line) => line.slice(0, line.indexOf(": binary:"))));
})();

// Line endings as stored in git (i/crlf), not as on disk: on Windows the working copy may show CRLF for LF files
const storedCrlf = new Set(git("ls-files", "--eol").split("\n").filter((line) => /^i\/crlf\b/.test(line)).map((line) => line.slice(line.indexOf("\t") + 1)));

const problems = [];
for (const path of files) {
  if (!existsSync(path)) continue;
  const size = statSync(path).size;
  // A path that starts with a drive or user folder is a copy an agent made by mistake (pagina-personal, 09/12/2026)
  if (/^(c|C)\/Users\/|^[A-Za-z]:\/|^Users\/[^/]+\/(Desktop|AppData)/.test(path)) problems.push(`Local computer path committed by mistake: ${path}`);
  const forbidden = forbiddenFiles.find(({ regex }) => regex.test(path));
  if (forbidden) problems.push(`Forbidden file (${forbidden.glob}): ${path}`);
  if (size > maxMb * 1024 * 1024 && !allowLarge.some((regex) => regex.test(path))) problems.push(`Larger than ${maxMb} MB (${(size / 1024 / 1024).toFixed(1)} MB): ${path}`);
  if (binaryAttr.has(path) || size > 5 * 1024 * 1024) continue;
  const buffer = readFileSync(path);
  if (buffer.includes(0)) continue; // binary without an attribute
  const text = buffer.toString("utf8");
  if (storedCrlf.has(path) && !/\.(bat|cmd)$/i.test(path)) problems.push(`CRLF line endings stored in git (the repo uses LF; fix with git add --renormalize .): ${path}`);
  for (const { regex, why } of forbiddenText) if (regex.test(text)) problems.push(`${why}: ${path}`);
}

if (problems.length) {
  console.error(problems.map((problem) => `✗ ${problem}`).join("\n"));
  console.error(`\n✗ Guardian: ${problems.length} problem(s) in ${files.length} files. Settings: ${CONFIG_FILE}`);
  process.exit(1);
}
console.log(`✓ Guardian: ${files.length} files checked, no problems.`);
