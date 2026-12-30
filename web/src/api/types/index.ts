/**
 * 与后端 Rust 模型对应的前端类型，按业务域拆分后统一从这里导出。
 *
 * 具体类型定义由 ts-rs 从 Rust 模型生成到 ./generated/：
 * 修改 Rust 模型后运行 `cargo test` 重新生成，CI 会检查生成结果与仓库是否一致。
 * 仅 `Dimension` / `HideReason` 等纯前端字面量联合保留在各业务域文件里手写。
 */

export * from './collections'
export * from './data'
export * from './family'
export * from './hidden'
export * from './home'
export * from './media'
export * from './posts'
export * from './upload'
export * from './watch'
