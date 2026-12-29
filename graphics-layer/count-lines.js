// Counts the lines of code of the layer for the number at the top of README.md.
// Run: node count-lines.js   (in this folder)
//
// Counted: src/, metal4/src/, metal4/native/ and metal4/build.rs.
// Not counted: blank lines; lines that are only a comment; tests (files and folders named for
// tests, the native test host, and in a file everything from its `#[cfg(test)] mod` on); and
// the files below, which hold only checks against the host and fall with it. A file that
// mixes a check with code of the layer counts whole as code until it is split.
const fs = require('fs');
const path = require('path');

const CHECKS = [
    /^src\/checking\//,
    /^src\/live\/watching_/,
    /^src\/live\/shadowing_/,
    /^src\/live\/comparing_/,
    /^src\/live\/describing_passes\.rs$/,
    /^src\/live\/host_checks\.rs$/,
    /^src\/live\/proved_passes\.rs$/,
    /^src\/live\/streamed_levels_against_the_host\.rs$/,
    /^metal4\/src\/(pass|copy)_compare\.rs$/,
    /^metal4\/native\/metal4_(pass|copy)_compare\.[hm]$/,
];
const TESTS = [/(^|\/)tests?(\/|\.rs$)/, /(^|\/)test_[^/]*$/];

function files(dir) {
    return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const at = path.posix.join(dir, entry.name);
        return entry.isDirectory() ? files(at) : /\.(rs|h|m)$/.test(entry.name) ? [at] : [];
    });
}

function code_lines(file) {
    const text = fs.readFileSync(file, 'utf8').split(/^#\[cfg\(test\)\]\n(?:pub(?:\([a-z]+\))? )?mod /m)[0];
    let in_block_comment = false;
    return text.split('\n').filter((line) => {
        const trimmed = line.trim();
        if (in_block_comment) {
            in_block_comment = !trimmed.includes('*/');
            return false;
        }
        if (trimmed.startsWith('/*')) {
            in_block_comment = !trimmed.includes('*/');
            return false;
        }
        return trimmed !== '' && !trimmed.startsWith('//');
    }).length;
}

let code = 0;
let checks = 0;
for (const file of [...files('src'), ...files('metal4/src'), ...files('metal4/native'), 'metal4/build.rs']) {
    if (TESTS.some((test) => test.test(file))) continue;
    if (CHECKS.some((check) => check.test(file))) checks += code_lines(file);
    else code += code_lines(file);
}
console.log(`lines of code without tests, comments and checks: ${code}`);
console.log(`lines of the checks left out (without tests and comments): ${checks}`);
