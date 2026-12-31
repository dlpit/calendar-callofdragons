<script lang="ts" module>
  // Icon nét 1.5px vẽ trên lưới 16; dùng currentColor để ăn theo màu chữ
  const PATHS = {
    expand: 'M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5L9 7M2.5 13.5L7 9',
    collapse: 'M13.5 6.5h-4v-4M2.5 9.5h4v4M9.5 6.5L14 2M6.5 9.5L2 14',
    close: 'M4 4l8 8M12 4l-8 8',
    plus: 'M8 3v10M3 8h10',
    'chevron-left': 'M10 3.5L5.5 8l4.5 4.5',
    'chevron-right': 'M6 3.5L10.5 8 6 12.5',
    'chevron-down': 'M4 6l4 4 4-4',
    minimize: 'M3.5 8.5h9',
    edit: 'M10.5 2.5l3 3-7.5 7.5H3v-3z M9 4l3 3',
    trash: 'M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5',
    bell: 'M4 11V7a4 4 0 018 0v4l1 1.5H3zM6.5 14h3',
    settings:
      'M8 10.2a2.2 2.2 0 100-4.4 2.2 2.2 0 000 4.4zM8 1.5v1.8M8 12.7v1.8M3.4 3.4l1.3 1.3M11.3 11.3l1.3 1.3M1.5 8h1.8M12.7 8h1.8M3.4 12.6l1.3-1.3M11.3 4.7l1.3-1.3',
    play: 'M5 3.5v9l7-4.5z',
    spine: 'M8 2v12M8 5.5l3.5-2M8 9L4.5 7M8 12.5l3.5-2',
    eye: 'M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 10a2 2 0 100-4 2 2 0 000 4z',
    copy: 'M5.5 5.5h7v8h-7zM3.5 10.5v-8h7',
  } as const;
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 16, class: cls = '' }: { name: IconName; size?: number; class?: string } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 16 16"
  aria-hidden="true"
  class={cls}
  fill="none"
  stroke="currentColor"
  stroke-width="1.5"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={PATHS[name]} />
</svg>
