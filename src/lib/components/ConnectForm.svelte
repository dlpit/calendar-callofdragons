<script lang="ts">
  import { api, errorText } from '$lib/api';
  import { data } from '$lib/data.svelte';
  import type { SyncStatus } from '$lib/types';

  // Một ô dán duy nhất: cloud tự xác định chuỗi là Chỉ xem hay Quản trị (whoami), app chỉ đổi lời dẫn.
  let { onconnected }: { onconnected?: (s: SyncStatus) => void } = $props();

  let admin = $state(false);
  let text = $state('');
  let busy = $state(false);
  let error = $state('');

  async function connect() {
    busy = true;
    error = '';
    try {
      const s = await api.syncConnect(text);
      data.sync = s;
      text = '';
      onconnected?.(s);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const field = 'num rounded-panel border border-line bg-ground px-3 py-2 text-[13px] outline-none focus:border-line-strong';
</script>

<form
  class="flex flex-col gap-2"
  onsubmit={(e) => {
    e.preventDefault();
    if (text.trim() && !busy) void connect();
  }}
>
  <label for="connect-text" class="text-[13px] font-semibold text-ink-2">
    {admin ? 'Cấu hình Quản trị' : 'Chuỗi chia sẻ Chỉ xem'}
  </label>
  {#if admin}
    <!-- Ô mật khẩu: mã Quản trị không hiện ra màn hình (an toàn khi đang stream) -->
    <input id="connect-text" type="password" autocomplete="off" spellcheck="false" bind:value={text} placeholder="Dán cấu hình Quản trị" class={field} />
  {:else}
    <textarea
      id="connect-text"
      bind:value={text}
      rows="3"
      spellcheck="false"
      placeholder={'{"calendar_config":1,"role":"viewer",…}'}
      class="{field} resize-none"
    ></textarea>
  {/if}
  {#if error}<p class="text-[13px] text-danger" role="alert">{error}</p>{/if}
  <div class="flex items-center justify-between gap-3">
    <button type="button" onclick={() => ((admin = !admin), (text = ''), (error = ''))} class="text-xs text-ink-2 underline-offset-2 hover:text-ink hover:underline">
      {admin ? 'Dùng chuỗi chia sẻ Chỉ xem' : 'Nhập mã Quản trị'}
    </button>
    <button type="submit" disabled={!text.trim() || busy} class="h-9 rounded-panel bg-invert px-4 text-sm font-semibold text-on-invert disabled:opacity-50">
      {busy ? 'Đang kết nối…' : 'Kết nối'}
    </button>
  </div>
</form>
