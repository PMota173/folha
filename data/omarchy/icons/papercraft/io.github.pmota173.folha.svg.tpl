<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <title>Folha</title>
  <defs>
    <linearGradient id="main" x1="0" y1="0" x2="1" y2="1">
      <stop stop-color="{{ icon_main }}"/>
      <stop offset="1" stop-color="{{ icon_main_end }}"/>
    </linearGradient>
    <rect id="page" x="48" y="48" width="416" height="416" rx="84"/>
    <path id="leaf" fill-rule="evenodd" d="M256 70C107 182 96 320 245 390V434H267V390C416 320 405 182 256 70Z
      M267 106Q290 127 307 146H267Z
      M267 163H320Q329 175 336 188H267Z
      M267 205H344Q349 218 351 230H267Z
      M267 247H353Q354 260 351 272H267Z
      M267 289H347Q342 302 334 314H267Z
      M267 331H320Q300 352 267 367Z"/>
  </defs>
  <use href="#page" fill="{{ icon_shadow }}" y="10"/>
  <use href="#page" fill="url(#main)"/>
  <use href="#leaf" fill="{{ icon_shadow }}" opacity=".24" y="7"/>
  <use href="#leaf" fill="{{ icon_paper }}"/>
</svg>
