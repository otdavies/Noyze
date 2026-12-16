import type { Config } from 'tailwindcss';

/** Console palette: graphite surfaces, mint for "on", amber for transport/attention. */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        ink: {
          950: '#0B0D0E',
          900: '#101214',
          800: '#15181A',
          700: '#181B1E',
          600: '#1F2327',
          500: '#262B30',
          400: '#30363B',
          300: '#454D54',
        },
        label: '#98A2AA',
        dim: '#69737B',
        text: '#E8EAE7',
        mint: { DEFAULT: '#61DFBC', dim: '#2F7A66', glow: '#61DFBC33' },
        amber: { DEFAULT: '#FFB454', dim: '#8A6331' },
        hot: '#FF555D',
      },
      fontFamily: {
        sans: ['"IBM Plex Sans"', 'system-ui', 'sans-serif'],
        mono: ['"IBM Plex Mono"', 'ui-monospace', 'monospace'],
      },
      fontSize: {
        '2xs': ['10px', '14px'],
      },
      borderRadius: {
        DEFAULT: '4px',
      },
    },
  },
  plugins: [],
} satisfies Config;
