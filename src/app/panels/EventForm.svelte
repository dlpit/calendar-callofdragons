<script lang="ts">
  import { untrack } from 'svelte';
  import { api, errorText } from '$lib/api';
  import { data } from '$lib/data.svelte';
  import { conversionLine, HOUR, MINUTE, shiftWeekdays, toInputs, wallToUtc, WEEKDAY_SHORT, ZONE_LABEL, type Zone } from '$lib/time';
  import type { EventDetail, EventDraft, Recurrence } from '$lib/types';
  import ServerBadge from '$lib/components/ServerBadge.svelte';
  import Segmented from '$lib/components/Segmented.svelte';

  // Form 0.6.0: tên, server, giờ (UTC hoặc giờ VN) + 1 dòng quy đổi, lặp lại, mốc lớn, ghi chú ngắn.
  // Nhắc trước 5 phút, chuông và kênh Telegram/Discord không chỉnh ở đây (Rust chuẩn hóa khi lưu).
  let {
    edit,
    defaultDay,
    defaultServers,
    onclose,
  }: { edit: EventDetail | null; defaultDay: number; defaultServers: number[]; onclose: () => void } = $props();

  type Repeat = 'none' | 'daily' | 'everyN' | 'weekly' | 'interval';
  // Thứ Hai đầu tuần, giá trị lưu vẫn theo chuẩn 0 = Chủ Nhật
  const WEEK_ORDER = [1, 2, 3, 4, 5, 6, 0];

  // Form được tạo mới mỗi lần mở nên chỉ cần giá trị props lúc khởi tạo
  const { ev, initNote, initIds, startDay } = untrack(() => ({
    ev: edit?.event,
    initNote: edit?.note ?? '',
    initIds: edit ? [edit.event.serverId] : defaultServers.length ? [...defaultServers] : data.servers.slice(0, 1).map((s) => s.id),
    startDay: defaultDay,
  }));

  let title = $state(ev?.title ?? '');
  let serverIds = $state<number[]>(initIds);
  // Mặc định nhập theo giờ UTC của game (giờ hiện trong ảnh chụp sự kiện)
  const INIT_ZONE: Zone = 'utc';
  let zone = $state<Zone>(INIT_ZONE);

  // Giờ mặc định: nửa giờ tròn kế tiếp nếu là hôm nay, không thì 07:00 giờ VN (= 00:00 UTC, reset ngày)
  function initialStart(): number {
    if (ev) return ev.startUtc;
    const now = Date.now();
    if (now >= startDay && now < startDay + 24 * HOUR) return Math.ceil(now / (30 * MINUTE)) * 30 * MINUTE;
    return startDay + 7 * HOUR;
  }
  const init = toInputs(initialStart(), INIT_ZONE);
  let date = $state(init.date);
  let time = $state(init.time);
  // Giữ thời lượng: > 0 thì widget/timeline hiện "Đang diễn ra" trong khoảng đó (như 0.5.0)
  let durationMin = $state(ev?.durationMin ?? 0);

  const r = ev?.recurrence ?? null;
  let repeat = $state<Repeat>(
    !r ? 'none' : r.kind === 'daily' ? (r.every === 1 ? 'daily' : 'everyN') : r.kind === 'weekly' ? 'weekly' : 'interval',
  );
  let everyN = $state(r?.kind === 'daily' && r.every > 1 ? r.every : 2);
  // Ô chọn thứ hiện theo hệ giờ đang nhập; lưu luôn theo thứ của giờ UTC
  let weekDays = $state<number[]>(r?.kind === 'weekly' ? [...r.days] : []);
  let intervalH = $state(r?.kind === 'interval' ? r.everyMin / 60 : 4);
  let untilDate = $state(ev?.untilUtc ? toInputs(ev.untilUtc, INIT_ZONE).date : '');
  let isMajor = $state(ev?.isMajor ?? false);
  let note = $state(initNote);
  let error = $state('');
  let saving = $state(false);

  const selected = $derived(serverIds.map((id) => data.serverById.get(id)).filter((s) => !!s));
  const startUtc = $derived(date && time ? wallToUtc(date, time, zone) : null);

  /** Đổi hệ giờ nhập mà vẫn giữ nguyên thời điểm (và thứ trong tuần). */
  function switchZone(next: Zone) {
    if (startUtc !== null) {
      const v = toInputs(startUtc, next);
      weekDays = shiftWeekdays(weekDays, startUtc, zone, next);
      if (untilDate) untilDate = toInputs(wallToUtc(untilDate, '23:59', zone), next).date;
      date = v.date;
      time = v.time;
    }
    zone = next;
  }

  function toggleServer(id: number) {
    if (ev) serverIds = [id];
    else serverIds = serverIds.includes(id) ? serverIds.filter((x) => x !== id) : [...serverIds, id];
  }

  function recurrence(at: number): Recurrence | null {
    switch (repeat) {
      case 'none':
        return null;
      case 'daily':
        return { kind: 'daily', every: 1 };
      case 'everyN':
        return { kind: 'daily', every: Math.max(2, Math.round(everyN)) };
      case 'weekly':
        return { kind: 'weekly', days: zone === 'utc' ? [...weekDays].sort() : shiftWeekdays(weekDays, at, 'vn', 'utc') };
      case 'interval':
        return { kind: 'interval', everyMin: Math.max(15, Math.round(intervalH * 60)) };
    }
  }

  function draftFor(serverId: number, at: number): EventDraft {
    const rec = recurrence(at);
    // Ngừng lặp ở cuối ngày đã chọn, cùng hệ giờ với ô nhập
    const until = rec && untilDate ? wallToUtc(untilDate, '23:59', zone) : null;
    return { serverId, title: title.trim(), startUtc: at, durationMin: Math.max(0, Math.round(durationMin || 0)), recurrence: rec, untilUtc: until, isMajor };
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    error = '';
    if (!title.trim()) return void (error = 'Nhập tên sự kiện');
    if (!selected.length) return void (error = 'Chọn ít nhất một server');
    if (startUtc === null) return void (error = 'Chọn ngày và giờ');
    if (repeat === 'weekly' && !weekDays.length) return void (error = 'Chọn ít nhất một thứ trong tuần');
    saving = true;
    try {
      const body = note.trim();
      if (ev) {
        await api.updateEvent(ev.id, draftFor(selected[0]!.id, startUtc));
        if (body !== initNote.trim()) await api.setEventNote(ev.id, body);
      } else {
        const ids = await api.createEvents(selected.map((s) => draftFor(s.id, startUtc)));
        if (body) for (const id of ids) await api.setEventNote(id, body);
      }
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      saving = false;
    }
  }

  const field = 'h-10 rounded-panel border border-line bg-ground px-3 text-sm outline-none focus:border-line-strong';
  const label = 'flex flex-col gap-1.5 text-[13px] font-semibold text-ink-2';
  const chip = (on: boolean) =>
    `h-8 rounded-full border px-3 text-[13px] font-medium transition-colors ${on ? 'border-line-strong bg-raised text-ink' : 'border-line text-ink-2 hover:text-ink'}`;
</script>

<form onsubmit={submit} class="flex flex-col gap-5 p-5">
  <label class={label}>
    Tên sự kiện
    <!-- svelte-ignore a11y_autofocus -->
    <input bind:value={title} class={field} placeholder="Rally Behemoth, Dark Fort…" autofocus maxlength="120" />
  </label>

  <fieldset class="flex flex-col gap-2">
    <legend class="mb-2 text-[13px] font-semibold text-ink-2">
      {ev ? 'Server' : 'Server, chọn một hoặc nhiều để tạo cùng lúc'}
    </legend>
    <div class="flex flex-wrap gap-2">
      {#each data.servers as s (s.id)}
        {const on = $derived(serverIds.includes(s.id))}
        <button type="button" aria-pressed={on} onclick={() => toggleServer(s.id)} class="{chip(on)} flex items-center gap-2 pl-1.5">
          <ServerBadge server={s} size="sm" />{s.name}
        </button>
      {/each}
      {#if !ev && data.servers.length > 1}
        <button
          type="button"
          onclick={() => (serverIds = serverIds.length === data.servers.length ? [] : data.servers.map((s) => s.id))}
          class="h-8 px-2 text-[13px] font-medium text-ink-2 underline-offset-2 hover:underline"
        >
          {serverIds.length === data.servers.length ? 'Bỏ chọn hết' : 'Chọn tất cả'}
        </button>
      {/if}
    </div>
  </fieldset>

  <div class="flex flex-col gap-3">
    <div class="flex items-center gap-3">
      <span class="text-[13px] font-semibold text-ink-2">Nhập theo</span>
      <Segmented
        label="Nhập giờ theo"
        tone="soft"
        value={zone}
        onchange={switchZone}
        options={[
          { value: 'utc', label: ZONE_LABEL.utc },
          { value: 'vn', label: ZONE_LABEL.vn },
        ]}
      />
    </div>
    <div class="grid grid-cols-3 gap-3">
      <label class={label}>Ngày<input type="date" bind:value={date} class={field} /></label>
      <label class={label}>Giờ<input type="time" bind:value={time} class="{field} num" /></label>
      <label class={label}>Thời lượng, phút<input type="number" min="0" max="10080" bind:value={durationMin} class="{field} num" /></label>
    </div>
    {#if startUtc !== null}
      <!-- Một dòng quy đổi duy nhất cho cả form: mọi server cùng giờ UTC của game -->
      <p class="num rounded-panel bg-ground px-3 py-2.5 text-[13px]" aria-live="polite">{conversionLine(startUtc)}</p>
    {/if}
  </div>

  <div class="flex flex-col gap-3">
    <label class={label}>
      Lặp lại
      <select bind:value={repeat} class={field}>
        <option value="none">Không lặp</option>
        <option value="daily">Hàng ngày</option>
        <option value="everyN">Mỗi N ngày</option>
        <option value="weekly">Theo thứ trong tuần</option>
        <option value="interval">Theo chu kỳ giờ</option>
      </select>
    </label>
    {#if repeat === 'everyN'}
      <label class="{label} w-40">Mỗi bao nhiêu ngày<input type="number" min="2" max="365" bind:value={everyN} class="{field} num" /></label>
    {:else if repeat === 'interval'}
      <label class="{label} w-40">Mỗi bao nhiêu giờ<input type="number" min="0.25" step="0.25" bind:value={intervalH} class="{field} num" /></label>
    {:else if repeat === 'weekly'}
      <fieldset>
        <legend class="mb-2 text-[13px] font-semibold text-ink-2">Các thứ, theo {zone === 'utc' ? 'giờ UTC' : 'giờ VN'}</legend>
        <div class="flex flex-wrap gap-1.5">
          {#each WEEK_ORDER as d (d)}
            {const on = $derived(weekDays.includes(d))}
            <button
              type="button"
              aria-pressed={on}
              onclick={() => (weekDays = on ? weekDays.filter((x) => x !== d) : [...weekDays, d])}
              class="{chip(on)} w-11 px-0"
            >
              {WEEKDAY_SHORT[d]}
            </button>
          {/each}
        </div>
      </fieldset>
    {/if}
    {#if repeat !== 'none'}
      <label class="{label} w-52">Ngừng lặp sau ngày, để trống nếu không<input type="date" bind:value={untilDate} class={field} /></label>
    {/if}
  </div>

  <label class="flex items-center gap-2 text-sm">
    <input type="checkbox" bind:checked={isMajor} class="size-4 accent-[var(--s4)]" />Mốc lớn, hiện trên lịch tháng
  </label>

  <label class={label}>
    Ghi chú ngắn, tùy chọn
    <textarea
      bind:value={note}
      rows="2"
      maxlength="300"
      placeholder="Đội hình, tọa độ, việc cần nhớ"
      class="resize-none rounded-panel border border-line bg-ground px-3 py-2 text-sm font-normal text-ink outline-none focus:border-line-strong"
    ></textarea>
  </label>

  <p class="-mt-2 text-xs text-ink-2">Nhắc trước 5 phút trên PC và mọi kênh đang bật trong Cài đặt.</p>

  {#if error}<p role="alert" class="text-sm font-medium text-danger">{error}</p>{/if}

  <div class="flex justify-end gap-2 border-t border-line pt-4">
    <button type="button" onclick={onclose} class="h-10 rounded-panel border border-line px-4 text-sm font-medium hover:bg-raised">Hủy</button>
    <button type="submit" disabled={saving} class="h-10 rounded-panel bg-invert px-4 text-sm font-semibold text-on-invert disabled:opacity-60">
      {ev ? 'Lưu thay đổi' : selected.length > 1 ? `Tạo cho ${selected.length} server` : 'Tạo sự kiện'}
    </button>
  </div>
</form>
