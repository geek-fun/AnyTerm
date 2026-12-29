import { nextTick, ref, type Ref } from 'vue';
import { position, type InputEvent } from './protocol';

type Point = { clientX: number; clientY: number };
const distance = (a: Point, b: Point) => Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
const midpoint = (a: Point, b: Point) => ({
  clientX: (a.clientX + b.clientX) / 2,
  clientY: (a.clientY + b.clientY) / 2,
});

export const useDesktopTouch = (
  viewport: Readonly<Ref<HTMLElement | null>>,
  canvas: Readonly<Ref<HTMLCanvasElement | null>>,
  scale: Ref<string>,
  factor: Readonly<Ref<number>>,
  fit: Readonly<Ref<number>>,
  send: (events: InputEvent[]) => void,
) => {
  const zoom = ref(1);
  const contacts = new Map<number, Point>();
  let single: { start: Point; time: number; dragging: boolean } | undefined;
  let pair:
    | {
        start: Point;
        span: number;
        scale: number;
        anchor: Point;
        zooming: boolean;
        scroll: number;
      }
    | undefined;
  let revision = 0;

  const pointer = (p: Point, mask: number): InputEvent => ({
    kind: 'pointer',
    ...position(canvas.value!, p),
    mask,
  });
  const cancel = () => {
    revision++;
    contacts.clear();
    single = pair = undefined;
  };
  const endDrag = (): InputEvent[] => {
    const point = contacts.values().next().value;
    const events = single?.dragging && point && canvas.value ? [pointer(point, 0)] : [];
    cancel();
    return events;
  };
  const lostCapture = (id: number) => {
    if (contacts.has(id)) send(endDrag());
  };
  const startPair = () => {
    const [a, b] = contacts.values();
    const start = midpoint(a, b);
    const box = canvas.value!.parentElement!.getBoundingClientRect();
    pair = {
      start,
      span: Math.max(1, distance(a, b)),
      scale: factor.value,
      anchor: {
        clientX: (start.clientX - box.left) / factor.value,
        clientY: (start.clientY - box.top) / factor.value,
      },
      zooming: false,
      scroll: start.clientY,
    };
  };
  const movePair = () => {
    if (!pair || !viewport.value) return;
    const [a, b] = contacts.values();
    const center = midpoint(a, b);
    const span = distance(a, b);
    // The two contacts arrive as separate moves. Ignore transient diagonal
    // separation while both fingers travel together across the screen.
    const spread = Math.abs(span - pair.span);
    if (spread > Math.max(8, distance(center, pair.start))) pair.zooming = true;
    if (pair.zooming || pair.scale > fit.value + 0.001) {
      const next = pair.zooming ? (pair.scale * span) / pair.span : pair.scale;
      const value = Math.max(fit.value, Math.min(Math.max(4, fit.value * 4), next));
      zoom.value = value;
      scale.value = value === fit.value ? 'fit' : 'zoom';
      const { anchor } = pair;
      const version = ++revision;
      void nextTick(() => {
        if (version !== revision || !viewport.value) return;
        const bounds = viewport.value.getBoundingClientRect();
        viewport.value.scrollTo(
          anchor.clientX * value - (center.clientX - bounds.left),
          anchor.clientY * value - (center.clientY - bounds.top),
        );
      });
      return;
    }
    const delta = pair.scroll - center.clientY;
    if (Math.abs(delta) < 24) return;
    pair.scroll = center.clientY;
    send([pointer(center, delta > 0 ? 16 : 8), pointer(center, 0)]);
  };
  const touch = (event: PointerEvent) => {
    const { pointerId: id, type } = event;
    if (!canvas.value || !viewport.value) return;
    if (type === 'pointerdown') {
      contacts.set(id, event);
      if (contacts.size === 1) {
        single = { start: event, time: event.timeStamp, dragging: false };
      } else {
        if (single?.dragging) send([pointer(contacts.values().next().value!, 0)]);
        single = undefined;
        if (contacts.size === 2) startPair();
        else pair = undefined;
      }
      return;
    }
    if (!contacts.has(id)) return;
    contacts.set(id, event);
    if (type === 'pointermove') {
      if (pair) return movePair();
      if (!single) return;
      if (!single.dragging) {
        if (distance(single.start, event) < 7) return;
        single.dragging = true;
        send([pointer(single.start, 1)]);
      }
      send([pointer(event, 1)]);
      return;
    }
    contacts.delete(id);
    if (single) {
      const mask = event.timeStamp - single.time >= 500 ? 4 : 1;
      if (single.dragging) send([pointer(event, 0)]);
      else send([pointer(single.start, mask), pointer(single.start, 0)]);
    }
    // Never turn the final finger of a pinch into a new click.
    single = pair = undefined;
  };
  return { touch, zoom, endDrag, lostCapture, cancel };
};
