// 纯本地内联 SVG 封面占位图（零外网依赖、兼容所有浏览器内核）

function svgToDataUri(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
}

export const DEFAULT_TRACK_COVER = svgToDataUri(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">
    <defs>
      <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#e5e7eb"/>
        <stop offset="100%" stop-color="#d1d5dc"/>
      </linearGradient>
    </defs>
    <rect width="200" height="200" fill="url(#g)"/>
    <path fill="#99a1af" d="M126 56v58.2c-3.5-2-7.6-3.2-12-3.2-13.3 0-24 9.8-24 22s10.7 22 24 22 24-9.8 24-22V82h20V56h-32z"/>
  </svg>`
)

export const DEFAULT_ARTIST_COVER = svgToDataUri(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">
    <defs>
      <linearGradient id="ga" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#dbeafe"/>
        <stop offset="100%" stop-color="#e5e7eb"/>
      </linearGradient>
    </defs>
    <rect width="200" height="200" fill="url(#ga)"/>
    <circle cx="100" cy="78" r="30" fill="#99a1af"/>
    <path fill="#99a1af" d="M46 164c4-28 26-46 54-46s50 18 54 46H46z"/>
  </svg>`
)

export const DEFAULT_ALBUM_COVER = svgToDataUri(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">
    <defs>
      <linearGradient id="gal" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#e5e7eb"/>
        <stop offset="100%" stop-color="#cbd5e1"/>
      </linearGradient>
    </defs>
    <rect width="200" height="200" fill="url(#gal)"/>
    <circle cx="100" cy="100" r="56" fill="none" stroke="#99a1af" stroke-width="12"/>
    <circle cx="100" cy="100" r="16" fill="#99a1af"/>
  </svg>`
)

export const DEFAULT_PLAYLIST_COVER = svgToDataUri(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">
    <defs>
      <linearGradient id="gpl" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#dbeafe"/>
        <stop offset="100%" stop-color="#e5e7eb"/>
      </linearGradient>
    </defs>
    <rect width="200" height="200" fill="url(#gpl)"/>
    <path fill="#6a7282" d="M48 64h72v12H48zm0 28h72v12H48zm0 28h46v12H48zm86-56v52.4a18 18 0 1 0 12 17V76h20V64z"/>
  </svg>`
)
