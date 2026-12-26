// Lo stesso coltellino di tools/genera_logo.py: cambia solo il colore del manico.
const lama = (ang, l, w, c) => `<path transform="translate(18 42) rotate(${ang})" fill="${c}" d="M0 ${-w}H${l - 7}C${l - 1} ${-w} ${l + 1} 0 ${l + 2} ${w}H0Z"/>`;
export const coltellino = (c) => lama(-78, 34, 4, '#7a7b81') + lama(-42, 38, 4.5, '#9b9ca3') + lama(-8, 36, 4.5, '#bcbec6')
  + `<g transform="translate(18 42) rotate(24)"><rect x="-11" y="-9" width="46" height="18" rx="9" fill="${c}"/><circle r="3.6" fill="#ffedeb"/></g>`;
