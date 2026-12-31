<script lang="ts">
  import { api } from '$lib/api';
  import { clock } from '$lib/clock.svelte';
  import { data } from '$lib/data.svelte';
  import { describeRecurrence, statusOf } from '$lib/occurrence';
  import { countdown, hm, MINUTE, needsSeconds, utcHm } from '$lib/time';
  import type { EventDetail, Occurrence } from '$lib/types';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import Icon from '$lib/components/Icon.svelte';

  let {
    occ,
    onedit,
    onclear,
  }: { occ: Occurrence | undefined; onedit: (eventId: number) => void; onclear: () => void } = $props();

  const eventId = $derived(occ?.eventId);
  const server = $derived(occ ? data.serverById.get(occ.serverId) : undefined);

  let detail = $state<EventDetail | null>(null);
  let note = $state('');
  let noteFocused = false;
  let noteState = $state<'idle' | 'saving' | 'saved'>('idle');
  let confirmDelete = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const id = eventId;
    void data.version;
    if (id === undefined) {
      detail = null;
      return;
    }
    let live = true;
    void api.getEvent(id).then((d) => {
      if (!live) return;
      // Đang gõ ghi chú thì không ghi đè bằng bản vừa tải
      if (detail?.event.id !== d.event.id || !noteFocused) note = d.note ?? '';
      detail = d;
    });
    return () => {
      live = false;
    };
  });

  $effect(() => {
    void eventId;
    confirmDelete = false;
    noteState = 'idle';
  });

  const left = $derived(occ ? (clock.now >= occ.atUtc ? occ.endUtc : occ.atUtc) - clock.now : 0);
  $effect(() => {
    if (occ && !occ.done && needsSeconds(left)) return clock.needSeconds();
  });

  function onNoteInput() {
    const id = eventId;
    if (id === undefined) return;
    noteState = 'saving';
    clearTimeout(timer);
    timer = setTimeout(async () => {
      await api.setEventNote(id, note);
      noteState = 'saved';
    }, 500);
  }

  async function remove() {
    if (eventId === undefined) return;
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    await api.deleteEvent(eventId);
    onclear();
  }
</script>

<aside aria-label="Chi tiết sự kiện" class="flex w-[300px] flex-none flex-col gap-4 overflow-y-auto border-l border-line p-[18px]">
  {#if !occ}
    <p class="text-sm leading-relaxed text-ink-2">Chọn một việc trên timeline để xem chi tiết, viết ghi chú nhanh và chỉnh giờ nhắc.</p>
  {:else}
    {const st = $derived(statusOf(occ, clock.now))}
    {const urgent = $derived(st === 'upcoming' && left <= 5 * MINUTE)}
    <div class="flex items-center gap-2">
      <ServerBadge {server} />
      <span class="truncate text-[13px] text-ink-2">{server?.name}</span>
      <button type="button" aria-label="Bỏ chọn" onclick={onclear} class="-mr-2 ml-auto flex size-8 items-center justify-center rounded-md text-ink-2 hover:bg-raised hover:text-ink">
        <Icon name="close" size={12} />
      </button>
    </div>
    <h2 class="-mt-2 text-[22px] leading-tight font-semibold">{occ.title}</h2>

    <div
      class="flex items-center justify-between rounded-panel px-3 py-2.5 transition-colors duration-[240ms]
        {urgent ? 'bg-invert text-on-invert' : st === 'upcoming' ? 'border border-line' : 'bg-raised'}"
    >
      {#if st === 'done'}
        <span class="text-xl font-semibold">Đã xong</span>
      {:else if st === 'missed'}
        <span class="text-lg font-semibold">Đã qua, chưa tick</span>
      {:else}
        <span class="num text-4xl leading-none font-semibold">{countdown(left)}</span>
      {/if}
      <span class="num flex flex-col items-end gap-0.5 text-[13px]">
        <!-- Giờ VN = giờ UTC + 7 (mọi server chạy giờ UTC+0) -->
        <b>{st === 'ongoing' ? `đang diễn ra, tới ${hm(occ.endUtc)} giờ VN` : `${hm(occ.atUtc)} giờ VN`}</b>
        <span class="opacity-75">{utcHm(occ.atUtc)} UTC</span>
      </span>
    </div>

    <dl class="grid grid-cols-[96px_minmax(0,1fr)] items-center gap-x-3 gap-y-2.5 text-sm">
      <dt class="text-ink-2">Lặp lại</dt>
      <dd>{detail ? describeRecurrence(detail.event.recurrence) : ''}</dd>
      <dt class="text-ink-2">Thời lượng</dt>
      <dd>{occ.endUtc > occ.atUtc ? `${Math.round((occ.endUtc - occ.atUtc) / MINUTE)} phút, ${hm(occ.atUtc)} đến ${hm(occ.endUtc)}` : 'Một thời điểm'}</dd>
      <!-- 0.6.0: chuông và kênh nhắc theo Cài đặt chung, không chỉnh riêng từng sự kiện -->
      <dt class="text-ink-2">Âm thanh</dt>
      <dd>{data.settings.soundEnabled ? 'Chuông của app' : 'Tắt (trong Cài đặt)'}</dd>
      <dt class="text-ink-2">Nhắc trước</dt>
      <dd>5 phút, mọi kênh đang bật</dd>
    </dl>

    {#if occ.snoozeUntil && occ.snoozeUntil > clock.now}
      <p class="text-[13px] text-ink-2">Sẽ nhắc lại lúc <b class="num text-ink">{hm(occ.snoozeUntil)}</b></p>
    {/if}

    {#if !data.canEdit}
      {#if note.trim()}
        <section class="flex flex-col gap-2" aria-label="Ghi chú">
          <span class="text-[13px] font-semibold text-ink-2">Ghi chú</span>
          <p class="rounded-panel border border-line px-3 py-2.5 text-sm leading-normal whitespace-pre-wrap">{note}</p>
        </section>
      {/if}
    {:else}
    <label class="flex flex-col gap-2 text-[13px] font-semibold text-ink-2">
      Ghi chú ngắn
      <textarea
        bind:value={note}
        oninput={onNoteInput}
        onfocus={() => (noteFocused = true)}
        onblur={() => (noteFocused = false)}
        rows="4"
        placeholder="Đội hình, tọa độ, việc cần nhớ"
        class="w-full resize-none rounded-panel border border-line bg-surface px-3 py-2.5 text-sm leading-normal font-normal text-ink outline-none focus:border-line-strong"
      ></textarea>
    </label>
    <span class="-mt-2 text-xs text-ink-2" aria-live="polite">
      {noteState === 'saving' ? 'Đang lưu' : noteState === 'saved' ? 'Đã lưu' : 'Tự lưu khi gõ, dùng chung cho mọi lần lặp'}
    </span>
    {/if}

    <div class="flex flex-wrap gap-2">
      <button type="button" onclick={() => data.toggleDone(occ)} class="h-10 flex-1 rounded-panel bg-invert px-3 text-sm font-semibold text-on-invert">
        {occ.done ? 'Bỏ đánh dấu' : 'Đánh dấu xong'}
      </button>
      {#if !occ.done && st !== 'missed'}
        <button type="button" onclick={() => api.snooze(occ.eventId, occ.atUtc, 5)} class="h-10 rounded-panel border border-line px-3 text-sm font-medium hover:bg-raised">
          Nhắc lại 5 phút
        </button>
      {/if}
    </div>
    {#if !data.canEdit}
      <p class="text-xs leading-relaxed text-ink-2">Tick “Đã xong” chỉ lưu trên máy này.</p>
    {:else}
    <div class="flex gap-2">
      <button type="button" onclick={() => eventId !== undefined && onedit(eventId)} class="flex h-9 items-center gap-1.5 rounded-panel border border-line px-3 text-sm font-medium hover:bg-raised">
        <Icon name="edit" size={13} />Sửa
      </button>
      <button
        type="button"
        onclick={remove}
        class="flex h-9 items-center gap-1.5 rounded-panel border px-3 text-sm font-medium {confirmDelete ? 'border-danger text-danger' : 'border-line hover:bg-raised'}"
      >
        <Icon name="trash" size={13} />{confirmDelete ? (occ.recurring ? 'Xóa mọi lần lặp?' : 'Bấm lần nữa để xóa') : 'Xóa'}
      </button>
    </div>
    {/if}
  {/if}
</aside>
