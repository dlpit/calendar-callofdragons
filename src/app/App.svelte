<script lang="ts">
  import { fly } from 'svelte/transition';
  import { api, on } from '$lib/api';
  import { clock } from '$lib/clock.svelte';
  import { data, OccQuery } from '$lib/data.svelte';
  import { occKey, tallyByServer } from '$lib/occurrence';
  import { addDays, startOfDay, startOfMonth, startOfWeek } from '$lib/time';
  import { dur } from '$lib/motion';
  import type { EventDetail, MainShown, Server } from '$lib/types';
  import TitleBar from './TitleBar.svelte';
  import Sidebar from './Sidebar.svelte';
  import Toolbar from './Toolbar.svelte';
  import DayFishbone from './views/DayFishbone.svelte';
  import WeekMatrix from './views/WeekMatrix.svelte';
  import MonthGrid from './views/MonthGrid.svelte';
  import DetailPanel from './panels/DetailPanel.svelte';
  import EventForm from './panels/EventForm.svelte';
  import ServerForm from './panels/ServerForm.svelte';
  import SettingsPanel from './panels/SettingsPanel.svelte';
  import Sheet from '$lib/components/Sheet.svelte';
  import ConnectForm from '$lib/components/ConnectForm.svelte';
  import type { TimeMode, View } from './types';

  type SheetState =
    | { kind: 'event'; edit: EventDetail | null }
    | { kind: 'server'; server: Server | null }
    | { kind: 'settings' }
    | null;

  let view = $state<View>('day');
  let day = $state(startOfDay(Date.now()));
  let timeMode = $state<TimeMode>('vn');
  let filter = $state<number | null>(null);
  let selectedKey = $state<string | null>(null);
  let sheet = $state<SheetState>(null);
  /** Hướng điều hướng gần nhất, để view mới trượt vào đúng phía */
  let dir = $state(1);

  const range = $derived.by((): readonly [number, number] => {
    if (view === 'day') return [day, addDays(day, 1)];
    if (view === 'week') {
      const w = startOfWeek(day);
      return [w, addDays(w, 7)];
    }
    const g = startOfWeek(startOfMonth(day));
    return [g, addDays(g, 42)];
  });
  const q = new OccQuery(() => range);

  // Bộ đếm "còn X/Y" luôn tính cho hôm nay, dùng chung cho thanh tiêu đề và sidebar
  const todayStart = $derived(startOfDay(clock.now));
  const todayQ = new OccQuery(() => [todayStart, addDays(todayStart, 1)] as const);
  const tally = $derived(tallyByServer(todayQ.list.filter((o) => data.serverById.has(o.serverId))));

  const shown = $derived(q.list.filter((o) => data.serverById.has(o.serverId) && (filter === null || o.serverId === filter)));
  const selected = $derived(selectedKey ? q.list.find((o) => occKey(o) === selectedKey) : undefined);

  function navigate(step: number) {
    dir = step;
    day = view === 'day' ? addDays(day, step) : view === 'week' ? addDays(day, 7 * step) : startOfMonth(addDays(startOfMonth(day), step * 32));
  }

  function openDay(d: number) {
    dir = d >= day ? 1 : -1;
    day = startOfDay(d);
    view = 'day';
  }

  // Chưa có server thì mọi lối "thêm sự kiện" dẫn sang tạo server trước, vì sự kiện phải thuộc một server
  const noServers = $derived(data.ready && data.servers.length === 0);
  function addEvent() {
    if (!data.canEdit) return;
    sheet = noServers ? { kind: 'server', server: null } : { kind: 'event', edit: null };
  }

  function handleIntent(intent: string | null) {
    if (!data.canEdit) return;
    if (intent === 'new-event') addEvent();
    else if (intent === 'new-server') sheet = { kind: 'server', server: null };
  }

  // Mất quyền sửa giữa chừng (mã bị thu hồi / vừa chuyển sang Chỉ xem): đóng form đang mở
  $effect(() => {
    if (!data.canEdit && (sheet?.kind === 'event' || sheet?.kind === 'server')) sheet = null;
  });

  // Server đang lọc hoặc việc đang chọn vừa bị xóa (vd sau "Xóa toàn bộ dữ liệu mẫu") thì bỏ chọn
  $effect(() => {
    if (filter !== null && data.ready && !data.serverById.has(filter)) filter = null;
  });
  $effect(() => {
    if (selectedKey && q.loaded && !selected) selectedKey = null;
  });

  // Hiệu ứng mở/thu: chỉ transform + opacity, gốc biến đổi nằm phía có widget
  let anim = $state('win-in');
  let origin = $state('top left');
  $effect(() => {
    const off = on<MainShown>('main-shown', (p) => {
      origin = p.origin;
      anim = '';
      requestAnimationFrame(() => (anim = 'win-in'));
      handleIntent(p.intent);
    });
    void api.takeMainIntent().then(handleIntent);
    return () => void off.then((f) => f());
  });

  function collapse() {
    anim = 'win-out';
    setTimeout(() => void api.hideMain(), dur(180));
  }

  async function editEvent(eventId: number) {
    sheet = { kind: 'event', edit: await api.getEvent(eventId) };
  }
</script>

<div class="flex h-full flex-col {anim}" style:transform-origin={origin}>
  <TitleBar tally={tally.all} onsettings={() => (sheet = { kind: 'settings' })} oncollapse={collapse} onclose={() => api.hideMain()} />

  <div class="flex min-h-0 flex-1">
    <Sidebar
      {filter}
      tallies={tally.by}
      totalTally={tally.all}
      onfilter={(id) => (filter = id)}
      onaddserver={() => (sheet = { kind: 'server', server: null })}
      oneditserver={(s) => (sheet = { kind: 'server', server: s })}
    />

    <main class="flex min-w-0 flex-1 flex-col">
      <Toolbar
        {view}
        {day}
        {timeMode}
        onview={(v) => (view = v)}
        onnav={navigate}
        ontoday={() => openDay(Date.now())}
        ontimemode={(m) => (timeMode = m)}
        onadd={addEvent}
      />
      <div class="relative min-h-0 flex-1 overflow-hidden">
        {#if noServers && data.unconfigured}
          <!-- Máy mới: không nạp dữ liệu mẫu, chỉ hỏi chuỗi chia sẻ -->
          <section class="flex w-full max-w-[440px] flex-col gap-3 px-8 py-12">
            <h2 class="text-xl font-semibold">Kết nối lịch</h2>
            <p class="text-sm leading-relaxed text-ink-2">
              Dán chuỗi chia sẻ Chỉ xem mà Quản trị gửi cho bạn. Lịch, giờ nhắc và ghi chú tự cập nhật mỗi 2 phút; toast và chuông
              vẫn chạy trên máy này.
            </p>
            <ConnectForm />
          </section>
        {:else if noServers && !data.canEdit}
          <section class="flex max-w-[460px] flex-col items-start gap-3 px-8 py-12">
            <h2 class="text-xl font-semibold">Chưa có lịch</h2>
            <p class="text-sm leading-relaxed text-ink-2">
              {data.sync?.revoked
                ? 'Mã chia sẻ đã bị thu hồi. Nhập chuỗi chia sẻ mới trong Cài đặt.'
                : 'Mã chia sẻ này chưa có server nào, hoặc lịch đang tải từ cloud.'}
            </p>
          </section>
        {:else if noServers}
          <section class="flex max-w-[460px] flex-col items-start gap-3 px-8 py-12">
            <h2 class="text-xl font-semibold">Lịch đang trống</h2>
            <p class="text-sm leading-relaxed text-ink-2">
              Mỗi server có mã ngắn và màu riêng, mọi server theo giờ UTC của game. Sự kiện, lời nhắc và ghi chú đều
              gắn với một server, nên hãy thêm server trước.
            </p>
            <div class="flex gap-2 pt-1">
              <button
                type="button"
                onclick={() => (sheet = { kind: 'server', server: null })}
                class="h-9 rounded-full bg-invert px-4 text-sm font-semibold text-on-invert"
              >
                Thêm server
              </button>
              <button type="button" onclick={() => api.resetDemo()} class="h-9 rounded-full border border-line px-4 text-sm font-medium hover:bg-raised">
                Dùng dữ liệu mẫu
              </button>
            </div>
          </section>
        {:else}
          {#key `${view}:${range[0]}`}
            <div class="absolute inset-0" in:fly={{ x: 8 * dir, duration: dur(240) }}>
              {#if view === 'day'}
                <DayFishbone
                  {day}
                  occs={shown}
                  loaded={q.loaded}
                  {timeMode}
                  {selectedKey}
                  onselect={(k) => (selectedKey = k)}
                />
              {:else if view === 'week'}
                <WeekMatrix from={range[0]} occs={shown} {filter} {timeMode} onselect={(k) => (selectedKey = k)} onopenday={openDay} />
              {:else}
                <MonthGrid month={startOfMonth(day)} gridStart={range[0]} occs={shown} onopenday={openDay} />
              {/if}
            </div>
          {/key}
        {/if}
      </div>
    </main>

    {#if selected}
      <div class="flex" transition:fly={{ x: 16, duration: dur(200) }}>
        <DetailPanel occ={selected} onedit={editEvent} onclear={() => (selectedKey = null)} />
      </div>
    {/if}
  </div>
</div>

{#if sheet?.kind === 'event'}
  <Sheet title={sheet.edit ? 'Sửa sự kiện' : 'Thêm sự kiện'} width={600} onclose={() => (sheet = null)}>
    <EventForm
      edit={sheet.edit}
      defaultDay={view === 'day' ? day : startOfDay(Date.now())}
      defaultServers={filter !== null ? [filter] : []}
      onclose={() => (sheet = null)}
    />
  </Sheet>
{:else if sheet?.kind === 'server'}
  <Sheet title={sheet.server ? 'Sửa server' : 'Thêm server'} width={440} onclose={() => (sheet = null)}>
    <ServerForm
      server={sheet.server}
      onclose={() => (sheet = null)}
      ondeleted={(id) => {
        if (filter === id) filter = null;
        sheet = null;
      }}
    />
  </Sheet>
{:else if sheet?.kind === 'settings'}
  <Sheet title="Cài đặt" width={520} onclose={() => (sheet = null)}>
    <SettingsPanel />
  </Sheet>
{/if}
