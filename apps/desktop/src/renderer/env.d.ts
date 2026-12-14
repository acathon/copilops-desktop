/// <reference types="vite/client" />
import type { CopilopsBridge } from '../shared/bridge';

declare global {
  interface Window {
    copilops: CopilopsBridge;
  }
}
