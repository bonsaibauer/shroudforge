import type React from 'react'

export const iconPaths: Record<string, React.ReactNode> = {
  code: (
    <>
      <path d="m8 7-5 5 5 5M16 7l5 5-5 5M14 4l-4 16" />
    </>
  ),
  gitlab: (
    <>
      <path
        d="m12 21 9-7-3-11-3 8H9L6 3 3 14l9 7Z"
        fill="currentColor"
        stroke="none"
      />
    </>
  ),
  codeberg: (
    <>
      <path d="M12 3a9 9 0 1 0 9 9h-4a5 5 0 1 1-5-5V3Z" />
      <path d="M12 3v9h9a9 9 0 0 0-9-9Z" />
    </>
  ),
  version: (
    <>
      <path d="m3 7 4-4h10l4 4v10l-4 4H7l-4-4z" />
      <circle cx="9" cy="9" r="1" />
      <path d="m8 16 3-3 2 2 3-4" />
    </>
  ),
  'loader-eml': (
    <>
      <path d="M5 5.5 9.5 3h5L19 5.5v13L14.5 21h-5L5 18.5v-13Z" />
      <path d="m8 7 2 2m6-2-2 2m-5 5h6m-6 3h6M12 3v3" />
    </>
  ),
  'loader-shroudforge': (
    <>
      <path d="M13.5 2.5c.7 4.2-2 5.5-3.4 8.1-.7-1.4-1.1-2.7-.8-4.3-3.1 2.4-4.8 5-4.8 8.1A7.5 7.5 0 0 0 12 22a7.5 7.5 0 0 0 7.5-7.6c0-4.2-2.6-7.3-6-11.9Z" />
      <path d="M12.2 12.1c1.5 2.1 2.4 3.5 2.4 5.1A2.6 2.6 0 0 1 12 19.8a2.6 2.6 0 0 1-2.6-2.6c0-1.5.9-3.1 2.8-5.1Z" fill="currentColor" stroke="none" />
    </>
  ),
  'loader-shroudtopia': (
    <>
      <circle cx="12" cy="12" r="9" />
      <circle cx="12" cy="12" r="5" />
      <path d="m12 8 2 4-2 4-2-4 2-4Z" fill="currentColor" stroke="none" />
    </>
  ),
  'category-adventure': (
    <>
      <circle cx="12" cy="12" r="10" />
      <polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76" />
    </>
  ),
  'category-castle': (
    <>
      <path d="M3 21V8h4v3h3V8h4v3h3V8h4v13H3Z" />
      <path d="M3 8V4h4v4m3 0V4h4v4m3 0V4h4v4M9 21v-5a3 3 0 0 1 6 0v5" />
    </>
  ),
  'category-cursed': (
    <>
      <rect x="7" y="7.5" width="10" height="14" rx="5" />
      <polyline points="2 12.5 4 14.5 7 14.5" />
      <polyline points="22 12.5 20 14.5 17 14.5" />
      <polyline points="3 21.5 5 18.5 7 17.5" />
      <polyline points="21 21.5 19 18.5 17 17.5" />
      <polyline points="3 8.5 5 10.5 7 11.5" />
      <polyline points="21 8.5 19 10.5 17 11.5" />
      <line x1="12" y1="7.5" x2="12" y2="21.5" />
      <path d="M15.38 8.82A3 3 0 0 0 16 7h0a3 3 0 0 0-3-3h-2a3 3 0 0 0-3 3h0a3 3 0 0 0 .61 1.82" />
      <line x1="9" y1="4.5" x2="8" y2="2.5" />
      <line x1="15" y1="4.5" x2="16" y2="2.5" />
    </>
  ),
  'category-decoration': (
    <>
      <path d="M3 9 12 2l9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
      <polyline points="9 22 9 12 15 12 15 22" />
    </>
  ),
  'category-economy': (
    <>
      <line x1="12" y1="1" x2="12" y2="23" />
      <path d="M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6" />
    </>
  ),
  'category-equipment': (
    <>
      <path d="m17.573 20.038-13.724-12.125-1.096-5.158L7.838 4.06 19.47 18.206l-1.898 1.832Z" />
      <path d="m7.45 14.455-3.043 3.661 1.887 1.843 3.717-3.25M16.75 10.82l3.333-2.913 1.123-5.152-5.091 1.28-2.483 2.985M21.131 16.602l-5.187 5.01 2.596-2.508 2.667 2.761M2.828 16.602l5.188 5.01-2.597-2.508-2.667 2.761" />
    </>
  ),
  'category-food': (
    <>
      <path d="M2.27 21.7s9.87-3.5 12.73-6.36a4.5 4.5 0 0 0-6.36-6.37C5.77 11.84 2.27 21.7 2.27 21.7zM8.64 14l-2.05-2.04M15.34 15l-2.46-2.46" />
      <path d="M22 9s-1.33-2-3.5-2C16.86 7 15 9 15 9s1.33 2 3.5 2S22 9 22 9zM15 2s-2 1.33-2 3.5S15 9 15 9s2-1.84 2-3.5C17 3.33 15 2 15 2z" />
    </>
  ),
  'category-game-mechanics': (
    <>
      <line x1="4" y1="21" x2="4" y2="14" />
      <line x1="4" y1="10" x2="4" y2="3" />
      <line x1="12" y1="21" x2="12" y2="12" />
      <line x1="12" y1="8" x2="12" y2="3" />
      <line x1="20" y1="21" x2="20" y2="16" />
      <line x1="20" y1="12" x2="20" y2="3" />
      <line x1="1" y1="14" x2="7" y2="14" />
      <line x1="9" y1="8" x2="15" y2="8" />
      <line x1="17" y1="16" x2="23" y2="16" />
    </>
  ),
  'category-home': (
    <>
      <path d="m2 11 10-8 10 8M5 9v12h14V9M9 21v-7h6v7" />
      <path d="M17 5V3h3v5" />
    </>
  ),
  'category-library': (
    <>
      <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2Z" />
    </>
  ),
  'category-magic': (
    <>
      <path d="M15 4V2m0 14v-2M8 9h2m10 0h2m-4.2 2.8L19 13M15 9h0m2.8-2.8L19 5M3 21l9-9m.2-5.8L11 5" />
    </>
  ),
  'category-management': (
    <>
      <rect x="2" y="2" width="20" height="8" rx="2" ry="2" />
      <rect x="2" y="14" width="20" height="8" rx="2" ry="2" />
      <line x1="6" y1="6" x2="6.01" y2="6" />
      <line x1="6" y1="18" x2="6.01" y2="18" />
    </>
  ),
  'category-minigame': (
    <>
      <circle cx="12" cy="8" r="7" />
      <polyline points="8.21 13.89 7 23 12 20 17 23 15.79 13.88" />
    </>
  ),
  'category-mobs': (
    <>
      <rect x="3" y="3" width="18" height="18" />
      <path d="M6 6h4v4H6zm8 0h4v4h-4zm-4 4h4v2h2v6h-2v-2h-4v2H8v-6h2z" fill="currentColor" />
    </>
  ),
  'category-optimization': (
    <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
  ),
  'category-social': (
    <path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5z" />
  ),
  'category-sparkworks': (
    <g transform="matrix(1.12 0 0 1.12 -1.44 -1.44)">
      <circle cx="10" cy="14" r="5" />
      <circle cx="10" cy="14" r="2.2" />
      <path d="M10 9V7m0 12v2m5-7h2M5 14H3m10.5-3.5 1.4-1.4m-8.4 8.4-1.4 1.4m8.4-1.4 1.4 1.4m-8.4-8.4L5.1 9.1M19 2.5l.7 1.8 1.8.7-1.8.7L19 7.5l-.7-1.8-1.8-.7 1.8-.7z" />
    </g>
  ),
  'category-storage': (
    <>
      <polyline points="21 8 21 21 3 21 3 8" />
      <rect x="1" y="3" width="22" height="5" />
      <line x1="10" y1="12" x2="14" y2="12" />
    </>
  ),
  'category-technology': (
    <>
      <line x1="22" y1="12" x2="2" y2="12" />
      <path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11Z" />
      <line x1="6" y1="16" x2="6.01" y2="16" />
      <line x1="10" y1="16" x2="10.01" y2="16" />
    </>
  ),
  'category-transportation': (
    <>
      <rect x="1" y="3" width="15" height="13" />
      <polygon points="16 8 20 8 23 11 23 16 16 16 16 8" />
      <circle cx="5.5" cy="18.5" r="2.5" />
      <circle cx="18.5" cy="18.5" r="2.5" />
    </>
  ),
  'category-utility': (
    <>
      <rect x="2" y="7" width="20" height="14" rx="2" ry="2" />
      <path d="M16 21V5a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16" />
    </>
  ),
  'category-worldgen': (
    <path d="M3.055 11H5a2 2 0 0 1 2 2v1a2 2 0 0 0 2 2 2 2 0 0 1 2 2v2.945M8 3.935V5.5A2.5 2.5 0 0 0 10.5 8h.5a2 2 0 0 1 2 2 2 2 0 1 0 4 0 2 2 0 0 1 2-2h1.064M15 20.488V18a2 2 0 0 1 2-2h3.064M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z" />
  ),
  tag: (
    <>
      <path d="M20.59 13.41 11 3.83V3H4v7h.83l9.58 9.59a2 2 0 0 0 2.83 0l3.35-3.35a2 2 0 0 0 0-2.83Z" />
      <circle cx="7.5" cy="6.5" r=".5" />
    </>
  ),
  client: (
    <>
      <rect x="3" y="4" width="18" height="13" rx="2" />
      <path d="M8 21h8m-4-4v4" />
    </>
  ),
  server: (
    <>
      <rect x="4" y="3" width="16" height="8" rx="2" />
      <rect x="4" y="13" width="16" height="8" rx="2" />
      <path d="M8 7h.01M8 17h.01m4-10h4m-4 10h4" />
    </>
  ),
  store: (
    <>
      <path d="M4 10v10h16V10M3 10l2-6h14l2 6" />
      <path d="M3 10a3 3 0 0 0 6 0 3 3 0 0 0 6 0 3 3 0 0 0 6 0M9 20v-6h6v6" />
    </>
  ),
  heart: (
    <>
      <path d="M20.8 8.7c0 5.5-8.8 11-8.8 11s-8.8-5.5-8.8-11A4.7 4.7 0 0 1 12 6.1a4.7 4.7 0 0 1 8.8 2.6Z" />
    </>
  ),
  download: (
    <>
      <path d="M4 16v1a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-1m-4-4-4 4m0 0-4-4m4 4V4" />
    </>
  ),
  virustotal: (
    <path d="M10.87 12L0 22.68h24V1.32H0zm10.73 8.52H5.28l8.637-8.448L5.28 3.48H21.6z" fill="currentColor" stroke="none" />
  ),
  history: (
    <>
      <path d="M3 12a9 9 0 1 0 2.6-6.4L3 8" />
      <path d="M3 3v5h5m4-1v5l3 2" />
    </>
  ),
  patreon: (
    <>
      <circle cx="15" cy="8" r="5" />
      <path d="M4 3v18" />
    </>
  ),
  paypal: (
    <>
      <path d="M7 21 10 3h6a5 5 0 0 1 0 10h-4" />
      <path d="M5 21h5l1-7" />
    </>
  ),
  kofi: (
    <>
      <path d="M20.8 8.7c0 5.5-8.8 11-8.8 11s-8.8-5.5-8.8-11A4.7 4.7 0 0 1 12 6.1a4.7 4.7 0 0 1 8.8 2.6Z" />
      <path d="M8 10h8" />
    </>
  ),
  openCollective: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M16.5 7.5a6 6 0 1 0 0 9" />
    </>
  ),
  discord: (
    <g transform="translate(0 3) scale(.375)" fill="currentColor">
      <path
        d="M40.575 0C39.9562 1.09866 39.4006 2.2352 38.8954 3.397C34.0967 2.67719 29.2096 2.67719 24.3982 3.397C23.9057 2.2352 23.3374 1.09866 22.7186 0C18.2104 0.770324 13.8157 2.12155 9.64839 4.02841C1.38951 16.2652-.845688 28.1863.265599 39.9432C5.10222 43.517 10.5197 46.2447 16.2909 47.9874C17.5916 46.2447 18.7407 44.3883 19.7257 42.4562C17.8568 41.7616 16.0509 40.8903 14.3208 39.88C14.7755 39.5517 15.2175 39.2107 15.6468 38.8824C25.7873 43.6559 37.5316 43.6559 47.6847 38.8824C48.1141 39.236 48.5561 39.577 49.0107 39.88C47.2806 40.9029 45.4748 41.7616 43.5931 42.4688C44.5781 44.4009 45.7273 46.2573 47.028 48C52.7991 46.2573 58.2167 43.5422 63.0533 39.9684C64.3666 26.3299 60.8055 14.5099 53.6452 4.04104C49.4905 2.13418 45.0959 0.782952 40.5876 0.0252565L40.575 0ZM21.14 33.37a7 7 0 1 0 0-14a7 7 0 1 0 0 14ZM42.18 33.37a7 7 0 1 0 0-14a7 7 0 1 0 0 14Z"
        fillRule="evenodd"
        stroke="none"
      />
    </g>
  ),
  github: (
    <>
      <path
        d="M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.87c-2.78.6-3.37-1.18-3.37-1.18-.45-1.16-1.11-1.47-1.11-1.47-.91-.62.07-.61.07-.61 1 .07 1.53 1.03 1.53 1.03.9 1.53 2.35 1.09 2.92.83.09-.65.35-1.09.64-1.34-2.22-.25-4.55-1.11-4.55-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.64 0 0 .84-.27 2.75 1.02A9.55 9.55 0 0 1 12 6.84c.85 0 1.7.11 2.5.34 1.91-1.29 2.75-1.02 2.75-1.02.55 1.37.2 2.39.1 2.64.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.69-4.57 4.93.36.31.68.92.68 1.86v2.75c0 .27.18.58.69.48A10 10 0 0 0 12 2Z"
        fill="currentColor"
      />
    </>
  ),
  coffee: (
    <>
      <path d="M4 8h13v5a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6V8Z" />
      <path d="M17 10h1.5a2.5 2.5 0 0 1 0 5H17M7 2v3m4-3v3m4-3v3" />
    </>
  ),
  trash: (
    <>
      <path d="M3 6h18M8 6V4h8v2m3 0-1 14H6L5 6" />
      <path d="M10 10v6m4-6v6" />
    </>
  ),
  chirper: (
    <path
      d="M22 5.9c-.7.3-1.5.5-2.3.6a4 4 0 0 0 1.8-2.2 8.1 8.1 0 0 1-2.6 1A4 4 0 0 0 12 9v.9a11.4 11.4 0 0 1-8.3-4.2s-3.6 8.1 4.5 11.7A12.5 12.5 0 0 1 2 19c8.1 4.5 18 0 18-10.5 0-.3 0-.6-.1-.9A8.2 8.2 0 0 0 22 5.9Z"
      fill="currentColor"
      stroke="none"
    />
  ),
  issue: (
    <>
      <path d="M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20Z" />
      <path d="M12 7v6m0 4h.01" />
    </>
  ),
  overview: (
    <>
      <path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" />
    </>
  ),
  activity: (
    <>
      <path d="M3 12h4l2-6 4 12 2-6h6" />
    </>
  ),
  news: (
    <>
      <path d="M5 4h14v16H5zM8 8h8M8 12h8M8 16h5" />
    </>
  ),
  wiki: (
    <>
      <path d="M12 5v16M3 4h5a4 4 0 0 1 4 2 4 4 0 0 1 4-2h5v15h-5a4 4 0 0 0-4 2 4 4 0 0 0-4-2H3V4Z" />
      <path d="M6 8h3M6 12h3m6-4h3m-3 4h3" />
    </>
  ),
  discover: (
    <>
      <circle cx="11" cy="11" r="7" />
      <path d="m16 16 5 5M11 8v6m-3-3h6" />
    </>
  ),
  installed: (
    <>
      <path d="M4 7h16v13H4zM8 7V4h8v3M8 11h8M8 15h5" />
    </>
  ),
  updates: (
    <>
      <path d="M20 7v5h-5M4 17v-5h5" />
      <path d="M6.1 8A7 7 0 0 1 18 6l2 6M17.9 16A7 7 0 0 1 6 18l-2-6" />
    </>
  ),
  compatibility: (
    <>
      <path d="M8 3v4M16 3v4M6 7h12v4a6 6 0 0 1-12 0V7Zm6 10v4" />
    </>
  ),
  settings: (
    <>
      <circle cx="12" cy="12" r="3" />
      <path
        d="M19 13.5v-3l-2.1-.7a7 7 0 0 0-.7-1.6l1-2-2.1-2.1-2 1a7 7 0 0 0-1.6-.7L10.5 2h-3l-.7 2.1a7 7 0 0 0-1.6.7l-2-1L1.1 5.9l1 2a7 7 0 0 0-.7 1.6L0 10.5v3l2.1.7c.2.6.4 1.1.7 1.6l-1 2 2.1 2.1 2-1c.5.3 1 .5 1.6.7l.7 2.1h3l.7-2.1c.6-.2 1.1-.4 1.6-.7l2 1 2.1-2.1-1-2c.3-.5.5-1 .7-1.6l2.1-.7Z"
        transform="translate(2 0) scale(.83)"
      />
    </>
  ),
  about: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v6m0-10h.01" />
    </>
  ),
  copy: (
    <>
      <rect x="8" y="8" width="12" height="12" rx="2" />
      <path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3" />
    </>
  ),
  refresh: (
    <>
      <path d="M20 6v6h-6M4 18v-6h6" />
      <path d="M6.5 8a7 7 0 0 1 12.8 2M17.5 16A7 7 0 0 1 4.7 14" />
    </>
  ),
  warning: (
    <>
      <path d="m12 3 10 18H2L12 3Z" />
      <path d="M12 9v5m0 3h.01" />
    </>
  ),
  check: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="m8 12 2.5 2.5L16 9" />
    </>
  ),
  search: (
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="m15.5 15.5 5 5" />
    </>
  ),
  chevron: <path d="m9 6 6 6-6 6" />,
  module: (
    <>
      <path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" />
    </>
  ),
  bolt: <path d="m13 2-9 12h7l-1 8 10-13h-7l1-7Z" />,
  blueprint: (
    <>
      <path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H20v17H6.5A2.5 2.5 0 0 1 4 17.5z" />
      <path d="M4 6h12M8 10h8m-8 4h6" />
    </>
  ),
}

export function Icon({ name }: { name: string }) {
  return (
    <svg
      className="icon"
      viewBox="0 0 24 24"
      aria-hidden
      fill="none"
      stroke="currentColor"
      strokeWidth={name === 'download' ? 2 : 1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {iconPaths[name] || iconPaths.about}
    </svg>
  )
}
