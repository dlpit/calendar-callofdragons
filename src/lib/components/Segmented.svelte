<script lang="ts" generics="T extends string">
  let {
    options,
    value,
    onchange,
    label,
    tone = 'invert',
  }: {
    options: { value: T; label: string }[];
    value: T;
    onchange: (v: T) => void;
    label: string;
    /** invert: lựa chọn chính (nền sáng); soft: lựa chọn phụ (nền nổi) */
    tone?: 'invert' | 'soft';
  } = $props();
</script>

<div role="group" aria-label={label} class="flex rounded-full border border-line p-0.5">
  {#each options as o (o.value)}
    {const on = $derived(o.value === value)}
    <button
      type="button"
      aria-pressed={on}
      onclick={() => onchange(o.value)}
      class="h-[30px] rounded-full px-3.5 text-[13px] font-semibold transition-colors duration-150
        {on ? (tone === 'invert' ? 'bg-invert text-on-invert' : 'bg-raised text-ink') : 'text-ink-2 hover:text-ink'}"
    >
      {o.label}
    </button>
  {/each}
</div>
