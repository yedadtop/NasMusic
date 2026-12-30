<template>
  <span
    class="playing-bars"
    :class="[
      playing ? 'is-playing' : 'is-paused',
      size === 'sm' ? 'bars-sm' : 'bars-md'
    ]"
    aria-hidden="true"
  >
    <i class="bar b1"></i>
    <i class="bar b2"></i>
    <i class="bar b3"></i>
  </span>
</template>

<script setup>
defineProps({
  playing: {
    type: Boolean,
    default: true
  },
  size: {
    type: String,
    default: 'md'
  }
})
</script>

<style scoped>
.playing-bars {
  display: inline-flex;
  align-items: flex-end;
  justify-content: center;
  gap: 2px;
}

.bars-md {
  height: 14px;
  width: 14px;
}

.bars-sm {
  height: 12px;
  width: 12px;
}

.bar {
  display: block;
  width: 2.5px;
  border-radius: 999px;
  background-color: currentColor;
  transform-origin: bottom center;
}

.bars-sm .bar {
  width: 2px;
}

.is-paused .b1 { height: 40%; }
.is-paused .b2 { height: 68%; }
.is-paused .b3 { height: 32%; }

.is-playing .b1 {
  height: 100%;
  animation: eqBar1 0.85s ease-in-out infinite;
}
.is-playing .b2 {
  height: 100%;
  animation: eqBar2 0.72s ease-in-out infinite;
}
.is-playing .b3 {
  height: 100%;
  animation: eqBar3 0.96s ease-in-out infinite;
}

@keyframes eqBar1 {
  0%, 100% { transform: scaleY(0.32); }
  50% { transform: scaleY(0.95); }
}

@keyframes eqBar2 {
  0%, 100% { transform: scaleY(0.88); }
  45% { transform: scaleY(0.28); }
}

@keyframes eqBar3 {
  0%, 100% { transform: scaleY(0.45); }
  55% { transform: scaleY(1); }
}
</style>
