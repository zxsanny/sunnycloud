type Rgb = [number, number, number];

const linear = (part: number) => (part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4);
const gamma = (part: number) =>
  part <= 0.0031308 ? part * 12.92 : 1.055 * part ** (1 / 2.4) - 0.055;

/** Lightness as people see it, and two axes of colour (OKLab). */
function toLab([red, green, blue]: Rgb): Rgb {
  const [r, g, b] = [linear(red / 255), linear(green / 255), linear(blue / 255)];
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function fromLab([light, a, b]: Rgb): Rgb {
  const l = (light + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (light - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (light - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const rgb = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
  return rgb.map((part) => Math.round(gamma(Math.min(1, Math.max(0, part))) * 255)) as Rgb;
}

function parse(colour: string): { rgb: Rgb; rest: string } | null {
  const hex = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(colour);
  if (hex?.[1]) {
    const value = parseInt(hex[1], 16);
    return { rgb: [value >> 16, (value >> 8) & 255, value & 255], rest: hex[2] ?? '' };
  }
  const parts = /^rgba?\((\d+), (\d+), (\d+)/.exec(colour);
  return parts ? { rgb: [Number(parts[1]), Number(parts[2]), Number(parts[3])], rest: '' } : null;
}

/**
 * The colours of a file on this page. A file is made for white paper: on a light page its colours stay, with white
 * being `paper`. On a dark one light and dark change places and the hue stays, so what could be told apart still can.
 */
export function coloursOn(paper: string, ink: string): (colour: string) => string {
  const from = parse(paper);
  const to = parse(ink);
  if (!from || !to) return (colour) => colour;
  const [white] = toLab(from.rgb);
  const [black] = toLab(to.rgb);
  const known = new Map<string, string>();
  const change = (colour: string) => {
    const parsed = parse(colour);
    if (!parsed) return colour;
    if (white > black) return colour.toLowerCase() === '#ffffff' ? paper : colour;
    const [light, a, b] = toLab(parsed.rgb);
    if (Math.hypot(a, b) < 0.004 && light > 0.999) return paper;
    const rgb = fromLab([black + (white - black) * light, a, b]);
    return `#${rgb.map((part) => part.toString(16).padStart(2, '0')).join('')}${parsed.rest}`;
  };
  return (colour) => {
    let now = known.get(colour);
    if (now === undefined) known.set(colour, (now = change(colour)));
    return now;
  };
}
