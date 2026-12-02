/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./src/renderer/index.html",
    "./src/renderer/overlay.html",
    "./src/renderer/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      fontFamily: {
        p3r: ['P3R-Display', 'Montserrat', 'sans-serif'],
        'p3r-head': ['P3R-Heading', 'Montserrat', 'sans-serif'],
        mono: ['Consolas', 'Fira Code', 'monospace'],
      },
      colors: {
        p3r: {
          bg: '#020A1B',
          abyss: '#04122E',
          panel: '#061430',
          panelAlt: '#0A1E46',
          border: '#184282',
          borderActive: '#1CE8FF',
          blue: '#0B5CFF',
          cyan: '#1CE8FF',
          cyanLight: '#C6F8FF',
          yellow: '#FFE277',
          red: '#FF2352',
          green: '#00E676',
          textMuted: '#89A8CC',
          textDim: '#4E6B90',
        },
        lol: {
          gold: '#C89B3C',
          darkBlue: '#0A1428',
          hextech: '#0AC8B9',
          navy: '#091428',
          card: '#1E2328',
        },
      },
    },
  },
  plugins: [],
};
