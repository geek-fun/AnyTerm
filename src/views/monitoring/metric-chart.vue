<template>
  <svg :viewBox="`0 0 ${width} ${height}`" preserveAspectRatio="none" aria-hidden="true">
    <path
      v-if="grid"
      class="chart-grid"
      :d="`M0 2H${width} M0 ${height / 2}H${width} M0 ${height - 2}H${width}`"
    />
    <path
      v-for="segment in segments"
      :key="segment[0].at"
      class="chart-line"
      :d="
        segment
          .map(({ at, value }, i) => `${i ? 'L' : 'M'}${x(at).toFixed(1)} ${y(value).toFixed(1)}`)
          .join(' ')
      "
    />
    <circle
      v-for="point in isolated"
      :key="point.at"
      :cx="x(point.at)"
      :cy="y(point.value)"
      r="2"
    />
  </svg>
</template>

<script setup lang="ts">
type Point = { at: number; value: number };
const props = defineProps<{
  points: Point[];
  gap: number;
  maximum?: number;
  from?: number;
  to?: number;
  grid?: boolean;
}>();
const width = computed(() => (props.grid ? 600 : 76));
const height = computed(() => (props.grid ? 126 : 22));
const segments = computed(() => {
  const segments: Point[][] = [];
  for (const point of props.points) {
    const previous = segments[segments.length - 1];
    const tail = previous?.[previous.length - 1];
    if (previous && tail && point.at - tail.at <= props.gap) previous.push(point);
    else segments.push([point]);
  }
  return segments;
});
const isolated = computed(() =>
  segments.value.flatMap(segment => (segment.length === 1 ? segment : [])),
);
const x = (at: number) => {
  const from = props.from ?? props.points[0]?.at ?? at;
  const to = props.to ?? props.points[props.points.length - 1]?.at ?? at;
  if (to <= from) return width.value - 2;
  return 2 + ((at - from) / (to - from)) * (width.value - 4);
};
const y = (value: number) =>
  height.value - 2 - ((height.value - 4) * value) / (props.maximum ?? 100);
</script>

<style scoped>
svg {
  display: block;
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: visible;
}
.chart-grid,
.chart-line {
  fill: none;
  vector-effect: non-scaling-stroke;
}
.chart-grid {
  stroke: hsl(var(--border));
}
.chart-line {
  stroke: hsl(var(--primary-text));
  stroke-width: 1.5px;
  stroke-linejoin: round;
  stroke-linecap: round;
}
circle {
  fill: hsl(var(--primary-text));
}
</style>
