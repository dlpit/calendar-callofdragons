<script lang="ts">
  import { api, errorText } from '$lib/api';
  import { data } from '$lib/data.svelte';
  import { untrack } from 'svelte';
  import { COLOR_TOKENS, type ColorToken, type Server } from '$lib/types';

  let { server, onclose, ondeleted }: { server: Server | null; onclose: () => void; ondeleted: (id: number) => void } = $props();

  const s = untrack(() => server);
  // Màu mặc định: màu đầu tiên chưa server nào dùng
  const freeColor = COLOR_TOKENS.find((c) => !data.servers.some((x) => x.color === c)) ?? 's1';

  let name = $state(s?.name ?? '');
  let code = $state(s?.code ?? `S${data.servers.length + 1}`);
  let color = $state<ColorToken>(s?.color ?? freeColor);
  let error = $state('');
  let confirmDelete = $state(false);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    error = '';
    try {
      // Mọi server theo giờ UTC+0 của game; kênh nhắc Telegram/Discord chỉnh chung trong Cài đặt
      await api.saveServer({ id: s?.id ?? null, name, code, color });
      onclose();
    } catch (err) {
      error = errorText(err);
    }
  }

  async function remove() {
    if (!s) return;
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    await api.deleteServer(s.id);
    ondeleted(s.id);
  }

  const field = 'h-10 rounded-panel border border-line bg-ground px-3 text-sm outline-none focus:border-line-strong';
  const label = 'flex flex-col gap-1.5 text-[13px] font-semibold text-ink-2';
</script>

<form onsubmit={submit} class="flex flex-col gap-5 p-5">
  <div class="grid grid-cols-[1fr_96px] gap-3">
    <!-- svelte-ignore a11y_autofocus -->
    <label class={label}>Tên server<input bind:value={name} class={field} placeholder="1286 Main" maxlength="40" autofocus /></label>
    <label class={label}>Mã, 1–4 ký tự<input bind:value={code} class="{field} num uppercase" maxlength="4" /></label>
  </div>

  <fieldset>
    <legend class="mb-2 text-[13px] font-semibold text-ink-2">Màu tuyến</legend>
    <div class="flex gap-2">
      {#each COLOR_TOKENS as c (c)}
        <label class="relative">
          <input type="radio" name="color" value={c} bind:group={color} class="peer sr-only" />
          <span
            class="num flex size-9 cursor-pointer items-center justify-center rounded-full text-xs font-semibold ring-offset-2 ring-offset-surface peer-checked:ring-2 peer-checked:ring-ink peer-focus-visible:ring-2 peer-focus-visible:ring-s4"
            style:background-color="var(--{c})"
            style:color="var(--chip-ink)"
          >
            {color === c ? code.toUpperCase() || 'S' : ''}
          </span>
          <span class="sr-only">Màu {c}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  <p class="text-[13px] text-ink-2">Server theo giờ UTC của Call of Dragons (00:00 UTC = 07:00 giờ VN là ngày mới).</p>

  {#if error}<p role="alert" class="text-sm font-medium text-danger">{error}</p>{/if}

  <div class="flex items-center gap-2 border-t border-line pt-4">
    {#if s}
      <button type="button" onclick={remove} class="h-10 rounded-panel border px-3 text-sm font-medium {confirmDelete ? 'border-danger text-danger' : 'border-line hover:bg-raised'}">
        {confirmDelete ? 'Xóa cả sự kiện của server?' : 'Xóa server'}
      </button>
    {/if}
    <button type="button" onclick={onclose} class="ml-auto h-10 rounded-panel border border-line px-4 text-sm font-medium hover:bg-raised">Hủy</button>
    <button type="submit" class="h-10 rounded-panel bg-invert px-4 text-sm font-semibold text-on-invert">{s ? 'Lưu' : 'Thêm server'}</button>
  </div>
</form>
