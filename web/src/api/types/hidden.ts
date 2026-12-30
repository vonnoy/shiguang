/** 设备维度隐藏相关类型
 *
 * 类型定义由 Rust 模型通过 ts-rs 生成到 ./generated/（运行 cargo test 重新生成，勿手改生成文件）。
 */

/** 隐藏原因：duplicate（重复）| ugly（不好看）| private（不想让某人看到） */
export type HideReason = 'duplicate' | 'ugly' | 'private'

export type { HiddenGroup } from './generated/HiddenGroup'
export type { HiddenItem } from './generated/HiddenItem'
