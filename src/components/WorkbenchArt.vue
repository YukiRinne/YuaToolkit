<template>
  <svg viewBox="0 0 240 170" fill="none" aria-hidden="true" class="workbench-art">
    <defs>
      <linearGradient id="wb-sapphire-cyan" x1="0%" y1="0%" x2="100%" y2="100%">
        <stop offset="0%" stop-color="var(--primary)" />
        <stop offset="100%" stop-color="var(--accent)" />
      </linearGradient>
      <radialGradient id="wb-halo" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color="var(--primary)" stop-opacity="0.22" />
        <stop offset="65%" stop-color="var(--accent)" stop-opacity="0.08" />
        <stop offset="100%" stop-color="var(--accent)" stop-opacity="0" />
      </radialGradient>
      <linearGradient id="wb-card-sheen" x1="0%" y1="0%" x2="100%" y2="100%">
        <stop offset="0%" stop-color="var(--surface)" stop-opacity="0.96" />
        <stop offset="100%" stop-color="var(--surface-soft)" stop-opacity="0.82" />
      </linearGradient>
    </defs>

    <circle cx="136" cy="84" r="76" fill="url(#wb-halo)" />
    <circle cx="136" cy="84" r="65" class="art-orbit" />
    <circle cx="136" cy="84" r="44" class="art-orbit-inner" />
    <path d="m60 130 64 21 76-24-64-21Z" class="art-shadow" />

    <g transform="rotate(-10 112 84)">
      <rect x="57" y="27" width="114" height="110" rx="16" class="art-card-back" />
    </g>

    <g transform="rotate(7 137 83)">
      <rect x="92" y="36" width="104" height="106" rx="15" class="art-card" />
      <rect x="93" y="37" width="102" height="104" rx="14" class="art-card-highlight" />
      <rect x="105" y="50" width="32" height="32" rx="10" fill="url(#wb-sapphire-cyan)" />
      <path d="m113 62 8-4 8 4v10l-8 4-8-4Zm0 0 8 4 8-4m-8 4v10" class="art-tile-glyph" stroke-width="1.65" stroke-linejoin="round" />
      <path d="M147 58h32M147 66h21M147 76h25M106 100h71M106 110h48" class="art-muted-line" stroke-width="4" stroke-linecap="round" />
      <rect x="148" y="121" width="31" height="10" rx="5" class="art-pill-accent" />
      <circle cx="155" cy="126" r="2.2" class="art-accent-dot" />
    </g>

    <g class="art-float-left">
      <rect x="40" y="86" width="50" height="48" rx="13" class="art-card" />
      <path d="m53 104 12-6 12 6-12 6Zm0 7 12 6 12-6" class="art-accent-line" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" />
    </g>

    <g class="art-float-right">
      <circle cx="198" cy="39" r="15" class="art-badge" />
      <path d="m192 39 4 4 8-8" class="art-accent-line" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
    </g>

    <path d="M36 48h10m-5-5v10" class="art-primary-line" stroke-width="2" stroke-linecap="round" />
    <path d="m211 107 2.5 6.5 6.5 2.5-6.5 2.5-2.5 6.5-2.5-6.5-6.5-2.5 6.5-2.5Z" class="art-star" />
    <circle cx="66" cy="29" r="3" class="art-accent-dot" opacity="0.7" />
  </svg>
</template>

<style scoped>
.art-orbit {
  stroke: var(--primary-border);
  stroke-width: 1;
  stroke-dasharray: 3 6;
  opacity: 0.75;
}

.art-orbit-inner {
  stroke: var(--border-strong);
  stroke-width: 1;
  stroke-dasharray: 2 5;
  opacity: 0.45;
}

.art-shadow {
  fill: var(--primary-soft);
  opacity: 0.85;
}

.art-card-back {
  fill: var(--primary-soft);
  stroke: var(--primary-border);
  stroke-width: 1.1;
}

.art-card {
  fill: url(#wb-card-sheen);
  stroke: var(--primary-border);
  stroke-width: 1.15;
}

.art-card-highlight {
  stroke: var(--surface);
  stroke-opacity: 0.5;
  stroke-width: 0.8;
}

.art-tile-glyph {
  stroke: #ffffff;
}

.art-muted-line {
  stroke: var(--primary-border);
  opacity: 0.72;
}

.art-pill-accent {
  fill: var(--accent-soft);
  stroke: var(--primary-border);
  stroke-width: 0.8;
}

.art-badge {
  fill: var(--surface-elevated);
  stroke: var(--primary-border);
  stroke-width: 1.1;
}

.art-primary-line {
  stroke: var(--primary);
}

.art-accent-line {
  stroke: var(--accent);
}

.art-accent-dot {
  fill: var(--accent);
}

.art-star {
  fill: var(--primary);
  opacity: 0.65;
}
</style>
