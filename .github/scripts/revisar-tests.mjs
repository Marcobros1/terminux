// Checks a worker's delivery before the coordinator presents its PR. Works in any git project.
// Usage: node revisar-entrega.mjs <worktree> [--spec <spec.md>] [--base <ref>]
//   Compares the worktree (commits + uncommitted + untracked files) with the merge base of --base (default origin/main).
// Exit code 1 when it finds a deleted or disabled test; 0 otherwise (warnings do not fail).
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { join, resolve, basename } from "node:path";

const args = process.argv.slice(2);
const option = (name) => { const index = args.indexOf(name); return index >= 0 ? args[index + 1] : undefined; };
const tree = args[0] && !args[0].startsWith("--") ? resolve(args[0]) : undefined;
if (!tree || !existsSync(join(tree, ".git"))) {
  console.error("Usage: node revisar-entrega.mjs <worktree> [--spec <spec.md>] [--base <ref>]");
  process.exit(1);
}
const git = (...gitArgs) => execFileSync("git", ["-C", tree, ...gitArgs], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
const tryGit = (...gitArgs) => { try { return git(...gitArgs).trim(); } catch { return ""; } };

const baseRef = option("--base") ?? (tryGit("rev-parse", "--verify", "origin/main") ? "origin/main" : "main");
const base = tryGit("merge-base", "HEAD", baseRef);
if (!base) { console.error(`Base ${baseRef} not found in ${tree}.`); process.exit(1); }

// What counts as a test, in the languages of Marco's projects
const TEST_FILE = /(^|\/)(tests?|__tests__|spec)\/|\.(test|spec)\.[cm]?[jt]sx?$|(^|\/)test_[^/]*\.py$|_test\.(py|go)$|_tests?\.(c|cc|cpp)$|Tests?\.cs$|Test\.java$/i;
const TEST_DECLARATIONS = [
  /^\s*x?(?:test|it|describe)(?:\.(?:skip|only|todo|each\([^)]*\)))?\s*\(\s*(["'`])(.+?)\1/, // JS/TS: test("name", ...)
  /^\s*(?:async\s+)?def\s+(test_\w+)/, //                                    Python
  /^\s*func\s+(Test\w+)\s*\(/, //                                             Go
  /^\s*(?:static\s+)?(?:void|int|bool)\s+(test_\w+)\s*\(/, //                 C/C++ (BRLoop: static void test_x(void))
  /^\s*\[(?:Fact|Theory|Test|TestMethod|TestCase[^\]]*)\]/, //                C# attributes
  /^\s*@(?:Test|ParameterizedTest)\b/, //                                     Java
];
const DISABLED = /\b(?:test|it|describe)\.(?:skip|only|todo)\s*\(|\bx(?:it|describe|test)\s*\(|@pytest\.mark\.skip|@unittest\.skip|\[Ignore\]|\[Fact\s*\(\s*Skip|t\.Skip\(|@Disabled\b/;
const declaration = (line) => {
  for (const pattern of TEST_DECLARATIONS) {
    const match = line.match(pattern);
    if (match) return (match[2] ?? match[1] ?? match[0]).trim();
  }
  return null;
};

const problems = [];
const warnings = [];

// Changed files, including uncommitted and untracked ones
const status = git("diff", "--name-status", base).trim().split("\n").filter(Boolean).map((line) => line.split("\t"));
const untracked = tryGit("ls-files", "--others", "--exclude-standard").split("\n").filter(Boolean);
const changed = [...status.map((parts) => parts.at(-1)), ...untracked];

for (const [kind, ...paths] of status) {
  if (kind.startsWith("D") && TEST_FILE.test(paths[0])) problems.push(`Deleted test file: ${paths[0]}`);
}

// Removed test declarations that do not come back elsewhere in the diff (a moved or reformatted test is fine)
const removed = new Map();
const added = new Set();
const testFiles = changed.filter((path) => TEST_FILE.test(path));
const diff = testFiles.length ? git("diff", "-U0", base, "--", ...testFiles.filter((path) => !untracked.includes(path))) : "";
let currentFile = "";
for (const line of diff.split("\n")) {
  // A deleted file shows "+++ /dev/null": keep the name from its "--- a/<path>" line
  if (line.startsWith("--- ")) { currentFile = line.replace(/^--- (a\/)?/, ""); continue; }
  if (line.startsWith("+++ ")) { if (!line.includes("/dev/null")) currentFile = line.replace(/^\+\+\+ (b\/)?/, ""); continue; }
  const name = declaration(line.slice(1));
  if (line.startsWith("-") && name) removed.set(`${currentFile}::${name}`, { file: currentFile, name });
  if (line.startsWith("+") && name) added.add(name);
  if (line.startsWith("+") && DISABLED.test(line)) problems.push(`Disabled or focused test (.skip/.only/Ignore) in ${currentFile}: ${line.slice(1).trim().slice(0, 100)}`);
}
for (const path of untracked.filter((file) => TEST_FILE.test(file))) {
  for (const line of readFileSync(join(tree, path), "utf8").split("\n")) {
    const name = declaration(line);
    if (name) added.add(name);
    if (DISABLED.test(line)) problems.push(`Disabled or focused test in the new file ${path}: ${line.trim().slice(0, 100)}`);
  }
}
// C#/Java attributes have no name: compare how many were removed and added
const attribute = (name) => /^[[@]/.test(name);
const removedAttributes = [...removed.values()].filter((entry) => attribute(entry.name)).length;
const addedAttributes = [...added].filter(attribute).length;
for (const { file, name } of removed.values()) {
  if (!attribute(name) && !added.has(name)) problems.push(`Existing test deleted: "${name}" (${file})`);
}
if (removedAttributes > addedAttributes) problems.push(`${removedAttributes - addedAttributes} more test attributes ([Fact], [Test], @Test...) removed than added.`);

// Files the spec does not mention
const spec = option("--spec");
if (spec) {
  if (!existsSync(spec)) warnings.push(`Spec not found: ${spec}.`);
  else {
    const text = readFileSync(spec, "utf8");
    const outside = changed.filter((path) => !text.includes(path) && !text.includes(basename(path)));
    if (outside.length) warnings.push(`Changed files the spec does not mention: ${outside.join(", ")}`);
  }
}
for (const path of changed) {
  const full = join(tree, path);
  if (existsSync(full) && statSync(full).isFile() && statSync(full).size > 2 * 1024 * 1024) warnings.push(`File larger than 2 MB: ${path}`);
}

console.log(`Delivery in ${tree}`);
console.log(`Base: ${baseRef} (${base.slice(0, 7)}); ${changed.length} changed files${untracked.length ? `, ${untracked.length} untracked` : ""}.`);
for (const problem of problems) console.log(`✗ ${problem}`);
for (const warning of warnings) console.log(`! ${warning}`);
if (!problems.length) console.log("✓ No test was deleted or disabled.");
process.exit(problems.length ? 1 : 0);
