<template>
  <div class="w-full h-full bg-[#f2f2f7] overflow-hidden">
    <div v-if="collageCovers.length === 4" class="grid grid-cols-2 grid-rows-2 w-full h-full">
      <img
        v-for="(url, idx) in collageCovers"
        :key="`${idx}-${url}`"
        :src="url"
        :alt="alt"
        loading="lazy"
        @error="onImgError"
        class="w-full h-full object-cover block"
      />
    </div>
    <img
      v-else
      :src="singleCover"
      :alt="alt"
      loading="lazy"
      @error="onImgError"
      class="w-full h-full object-cover block"
    />
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { DEFAULT_PLAYLIST_COVER } from '../utils/placeholderCover'

const props = defineProps({
  covers: {
    type: Array,
    default: () => []
  },
  cover: {
    type: String,
    default: ''
  },
  alt: {
    type: String,
    default: '播放列表封面'
  }
})

const collageCovers = computed(() => {
  const list = Array.isArray(props.covers) ? props.covers.filter(Boolean) : []
  return list.length >= 4 ? list.slice(0, 4) : []
})

const singleCover = computed(() => {
  if (props.cover) return props.cover
  if (Array.isArray(props.covers) && props.covers[0]) return props.covers[0]
  return DEFAULT_PLAYLIST_COVER
})

const onImgError = (e) => {
  if (e?.target && e.target.src !== DEFAULT_PLAYLIST_COVER) {
    e.target.src = DEFAULT_PLAYLIST_COVER
  }
}
</script>
