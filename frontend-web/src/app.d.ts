/// <reference types="vite/client" />

declare module 'swiper/css';
declare module 'swiper/css/pagination';
declare module 'swiper/swiper.css';
declare module 'swiper/modules/pagination.css';

declare global {
  namespace App {
    interface Error {
      message: string;
      code?: string;
    }
    interface Locals {}
    interface PageData {}
    interface PageState {}
    interface Platform {}
  }
}

export {};
