// 옛 화면 코드가 같이 쓰는 타입.
// Rust가 JSON으로 보내 주는 값은 모양을 Rust 쪽이 정하므로 any로 둔다 (src/bridge/launcher.ts의 invoke도 같다).
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
