<script lang="ts">
  import type { ReminderPayload, Server } from '$lib/types';
  import { hm, utcHm } from '$lib/time';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import Icon from '$lib/components/Icon.svelte';

  // Banner nhắc việc ngay trong widget: thay cho nút trên toast vốn không ổn định trên Windows
  let {
    reminder,
    server,
    ondone,
    onsnooze,
    onclose,
  }: {
    reminder: ReminderPayload;
    server: Server | undefined;
    ondone: () => void;
    onsnooze: () => void;
    onclose: () => void;
  } = $props();
</script>

<div role="alert" class="m-2 mb-0 flex flex-col gap-2 rounded-panel bg-invert p-3 text-on-invert">
  <div class="flex items-center gap-2">
    <Icon name="bell" size={14} />
    <span class="flex-1 text-[15px] leading-tight font-semibold">{reminder.headline}</span>
    <button type="button" aria-label="Đóng nhắc việc" onclick={onclose} class="-my-1 -mr-1 flex size-7 items-center justify-center rounded-md opacity-70 hover:opacity-100">
      <Icon name="close" size={12} />
    </button>
  </div>
  <div class="flex items-center gap-2 text-[13px]">
    <ServerBadge {server} size="sm" />
    <span class="truncate">{server?.name}</span>
    <span class="num ml-auto opacity-75">{hm(reminder.occUtc)} giờ VN · {utcHm(reminder.occUtc)} UTC</span>
  </div>
  <div class="grid grid-cols-2 gap-2">
    <button type="button" onclick={ondone} class="h-8 rounded-md bg-on-invert text-[13px] font-semibold text-invert">Đánh dấu xong</button>
    <button type="button" onclick={onsnooze} class="h-8 rounded-md border border-current/30 text-[13px] font-semibold">Nhắc lại 5 phút</button>
  </div>
</div>
