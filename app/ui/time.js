// Durations as the interface writes them.
/** A length as minutes, seconds and hundredths (04:09.00); with `precise`, to the millisecond for the editor. @param {number | null | undefined} sec */
export function fmtTime(sec, precise = false) {
  if (sec == null || !isFinite(sec)) return '';
  if (precise) return fmtTick(sec, true);
  const c = Math.round(sec * 100), two = (/** @type {number} */ n) => String(n).padStart(2, '0');
  return `${two(Math.floor(c / 6000))}:${two(Math.floor(c / 100) % 60)}.${two(c % 100)}`;
}
/** A point on a ruler, written short: seconds below a minute, then minutes and seconds. @param {number} sec */
export function fmtTick(sec, precise = false) {
  if (sec < 60) return precise ? sec.toFixed(3) + 's' : sec < 10 ? sec.toFixed(2) + 's' : sec.toFixed(1) + 's';
  const m = Math.floor(sec / 60), s = sec - m * 60;
  return `${m}:${(precise ? s.toFixed(3) : s.toFixed(0)).padStart(precise ? 6 : 2, '0')}`;
}
