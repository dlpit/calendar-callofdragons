/**
 * Một đồng hồ dùng chung cho mọi countdown của cửa sổ.
 * Mặc định tick mỗi phút, canh đúng đầu phút. Component nào cần giây thì gọi `needSeconds()`
 * và nhả khi không cần nữa. Cửa sổ bị ẩn thì dừng hẳn, hiện lại thì tick ngay.
 */
class Clock {
  now = $state(Date.now());
  #demand = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => (document.hidden ? this.#stop() : this.#tick()));
    }
    this.#schedule();
  }

  needSeconds(): () => void {
    this.#demand++;
    this.#schedule();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.#demand--;
      this.#schedule();
    };
  }

  #schedule() {
    clearTimeout(this.#timer);
    if (typeof document !== 'undefined' && document.hidden) return;
    const step = this.#demand > 0 ? 1000 : 60_000;
    const t = Date.now();
    // +8ms để chắc chắn đã qua ranh giới giây/phút khi callback chạy
    this.#timer = setTimeout(() => this.#tick(), step - (t % step) + 8);
  }

  #tick() {
    this.now = Date.now();
    this.#schedule();
  }

  #stop() {
    clearTimeout(this.#timer);
    this.#timer = undefined;
  }
}

export const clock = new Clock();
