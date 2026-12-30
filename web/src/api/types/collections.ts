/** 合集 / 标签 / 自动合集 / 自动打标相关类型
 *
 * 类型定义由 Rust 模型通过 ts-rs 生成到 ./generated/（运行 cargo test 重新生成，勿手改生成文件）。
 */

/** 标签维度：地点 / 主题 / 人物 / 事件（只给整理者看，浏览者界面不出现这个词） */
export type Dimension = 'location' | 'subject' | 'person' | 'event'

export type { AdminAutoCollection } from './generated/AdminAutoCollection'
export type { AdminCollectionDetail } from './generated/AdminCollectionDetail'
export type { AdminQueueItem } from './generated/AdminQueueItem'
export type { AutoCollectionDetail } from './generated/AutoCollectionDetail'
export type { AutoCollectionSummary } from './generated/AutoCollectionSummary'
export type { AutoTagOverview } from './generated/AutoTagOverview'
export type { AutoTagStatus } from './generated/AutoTagStatus'
export type { BatchTagResponse } from './generated/BatchTagResponse'
export type { ClearAutoTagsResponse } from './generated/ClearAutoTagsResponse'
export type { CollectionDetail } from './generated/CollectionDetail'
export type { CollectionSummary } from './generated/CollectionSummary'
export type { MergeTagsResponse } from './generated/MergeTagsResponse'
export type { PlaceCandidate } from './generated/PlaceCandidate'
export type { PlaceView } from './generated/PlaceView'
export type { QueueDay } from './generated/QueueDay'
export type { SavePlacesResponse } from './generated/SavePlacesResponse'
export type { TagBrief } from './generated/TagBrief'
export type { TagWithCount } from './generated/TagWithCount'
