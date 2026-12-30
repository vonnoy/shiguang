/** 一起看（同步放映房间）相关类型
 *
 * 类型定义由 Rust 模型通过 ts-rs 生成到 ./generated/（运行 cargo test 重新生成，勿手改生成文件）。
 */

export type { PlaybackState } from './generated/PlaybackState'
export type { WatchAction } from './generated/WatchAction'
export type { WatchClientMessage } from './generated/WatchClientMessage'
export type { WatchCreateResponse } from './generated/WatchCreateResponse'
export type { WatchRoomInfo } from './generated/WatchRoomInfo'
export type { WatchServerMessage } from './generated/WatchServerMessage'
