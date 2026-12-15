// From the repo root: node fixtures/print-barcode.cjs EAN_8 01234565 > card.svg
// Print at actual size (100%, not fit-to-page), then photograph one card at a time.
// The SVG is a print target, not an upload. Use EAN_8 01234566 to test checksum rejection.
const {readFileSync} = require('node:fs');
const {join} = require('node:path');

const quiet = 12; // White modules on each side, including for UPC-A and EAN-13.
const height = 64;

function card(format, digits, expected, modules) {
  // Matching mm dimensions and viewBox units give a 1 mm module pitch at 100%.
  const width = modules.length + 2 * quiet;
  const bars = Array.from(modules.matchAll(/1+/g), run =>
    `    <rect x="${quiet + run.index}" y="8" width="${run[0].length}" height="32"/>`).join('\n');
  const caption = expected === 'reject' ? 'Synthetic: invalid checksum' : 'Synthetic test fixture';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}mm" height="${height}mm" viewBox="0 0 ${width} ${height}" role="img" aria-labelledby="title">
  <title id="title">${format} ${digits} (${caption})</title>
  <rect width="${width}" height="${height}" fill="white"/>
  <g fill="black" shape-rendering="crispEdges">
${bars}
  </g>
  <text x="${width / 2}" y="49" text-anchor="middle" font-family="monospace" font-size="5">${format} ${digits}</text>
  <text x="${width / 2}" y="56" text-anchor="middle" font-family="sans-serif" font-size="4">${caption}</text>
</svg>
`;
}

function fail(message) {
  console.error(message);
  process.exitCode = 1;
}

function main(args) {
  const [format, digits] = args;
  const usage = 'Usage: node fixtures/print-barcode.cjs FORMAT DIGITS (one exact pair from retail-codes.txt)';
  if (args.length !== 2 || !/^[A-Z0-9_]+$/.test(format) || !/^[0-9]+$/.test(digits)) {
    return fail(usage);
  }
  let contents;
  try {
    contents = readFileSync(join(__dirname, 'retail-codes.txt'), 'utf8');
  } catch {
    return fail('Cannot read retail-codes.txt beside print-barcode.cjs.');
  }
  const row = contents.trim().split(/\r?\n/).map(line => line.trim().split(/\s+/))
    .find(([fixtureFormat, fixtureDigits]) => fixtureFormat === format && fixtureDigits === digits);
  if (!row) return fail(`Unknown synthetic fixture. ${usage}`);
  const [, , expected, modules] = row;
  if (row.length !== 4 || !/^[01]+$/.test(modules)) {
    return fail('Invalid module data in retail-codes.txt.');
  }
  // Render the supplied modules, even for an explicitly selected negative vector.
  process.stdout.write(card(format, digits, expected, modules));
}

main(process.argv.slice(2));
