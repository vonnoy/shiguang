//! 全局共享状态（Composition Root）：启动时构建所有 Repository 与 Service，
//! handler 通过 `State<AppState>` 拿到服务并调用其方法。
//!
//! 依赖方向：Repository（持有 SqlitePool）→ Service（持有 Repository / 其他 Service / Config）→ handler。

use std::sync::Arc;

use sqlx::SqlitePool;

use crate::client::ffmpeg::FfmpegClient;
use crate::config::{Config, WebMode};
use crate::repository::auto_collection::AutoCollectionRepository;
use crate::repository::auto_tag::AutoTagRepository;
use crate::repository::collection::CollectionRepository;
use crate::repository::hidden::HiddenRepository;
use crate::repository::interaction::InteractionRepository;
use crate::repository::media::MediaRepository;
use crate::repository::post::PostRepository;
use crate::repository::tag::TagRepository;
use crate::repository::trash::TrashRepository;
use crate::router::WebAssets;
use crate::service::auth::AuthService;
use crate::service::auto_collection::AutoCollectionService;
use crate::service::auto_tag::AutoTagService;
use crate::service::backup::BackupService;
use crate::service::collection::CollectionService;
use crate::service::hidden::HiddenService;
use crate::service::home::HomeService;
use crate::service::interaction::InteractionService;
use crate::service::live::LiveService;
use crate::service::media::MediaService;
use crate::service::post::PostService;
use crate::service::proxy::ProxyService;
use crate::service::rate_limit::WriteRateLimiter;
use crate::service::scanner::ScannerService;
use crate::service::search::SearchService;
use crate::service::similar::SimilarService;
use crate::service::tag::TagService;
use crate::service::thumbnail::ThumbnailService;
use crate::service::trash::TrashService;
use crate::service::tv::TvService;
use crate::service::upload::UploadService;
use crate::service::watch::WatchService;
use crate::service::watcher::WatcherService;

/// 所有业务服务的集合（每个服务在启动时创建一次，单例使用）。
pub struct Services {
    pub auth: Arc<AuthService>,
    pub backup: Arc<BackupService>,
    pub media: Arc<MediaService>,
    pub post: Arc<PostService>,
    pub collection: Arc<CollectionService>,
    pub tag: Arc<TagService>,
    pub hidden: Arc<HiddenService>,
    pub auto_tag: Arc<AutoTagService>,
    pub auto_collection: Arc<AutoCollectionService>,
    pub home: Arc<HomeService>,
    pub search: Arc<SearchService>,
    pub tv: Arc<TvService>,
    pub trash: Arc<TrashService>,
    pub scanner: Arc<ScannerService>,
    pub watcher: Arc<WatcherService>,
    pub proxy: Arc<ProxyService>,
    pub live: Arc<LiveService>,
    pub upload: Arc<UploadService>,
    pub thumbnail: Arc<ThumbnailService>,
    pub interaction: Arc<InteractionService>,
    pub similar: Arc<SimilarService>,
    pub write_limiter: Arc<WriteRateLimiter>,
    /// 一起看：内存放映房间（WebSocket 同步）
    pub watch: Arc<WatchService>,
}

impl Services {
    pub fn new(config: Arc<Config>, pool: SqlitePool) -> Self {
        // 数据访问层：每个 Repository 只持有连接池
        let media_repo = MediaRepository::new(pool.clone());
        let post_repo = PostRepository::new(pool.clone());
        let tag_repo = TagRepository::new(pool.clone());
        let collection_repo = CollectionRepository::new(pool.clone());
        let auto_collection_repo = AutoCollectionRepository::new(pool.clone());
        let auto_tag_repo = AutoTagRepository::new(pool.clone());
        let hidden_repo = HiddenRepository::new(pool.clone());
        let interaction_repo = InteractionRepository::new(pool.clone());
        let trash_repo = TrashRepository::new(pool.clone());

        // 外部工具客户端（ffmpeg / ffprobe）
        let ffmpeg = Arc::new(FfmpegClient::from_config(&config));

        // 基础工具服务
        let thumbnail = Arc::new(ThumbnailService::new(ffmpeg.clone()));
        let proxy = Arc::new(ProxyService::new(
            config.clone(),
            media_repo.clone(),
            ffmpeg.clone(),
        ));
        let live = Arc::new(LiveService::new(
            config.clone(),
            media_repo.clone(),
            ffmpeg.clone(),
        ));

        // 业务服务
        let auto_collection = Arc::new(AutoCollectionService::new(auto_collection_repo.clone()));
        let auto_tag = Arc::new(AutoTagService::new(
            config.clone(),
            auto_tag_repo.clone(),
            collection_repo.clone(),
            media_repo.clone(),
            tag_repo.clone(),
            auto_collection.clone(),
        ));
        let trash = Arc::new(TrashService::new(
            config.clone(),
            media_repo.clone(),
            trash_repo.clone(),
            auto_tag_repo.clone(),
            proxy.clone(),
            live.clone(),
            auto_collection.clone(),
        ));
        let auth = Arc::new(AuthService::new(
            config.deploy_mode,
            config.admin_password.clone(),
            config.upload_password.clone(),
            config.viewer_password.clone(),
        ));
        let media = Arc::new(MediaService::new(
            config.clone(),
            media_repo.clone(),
            hidden_repo.clone(),
        ));
        let collection = Arc::new(CollectionService::new(
            collection_repo.clone(),
            tag_repo.clone(),
        ));
        let tag = Arc::new(TagService::new(
            tag_repo.clone(),
            collection_repo.clone(),
            auto_collection.clone(),
        ));
        let hidden = Arc::new(HiddenService::new(
            hidden_repo.clone(),
            media_repo.clone(),
            collection_repo.clone(),
        ));
        let post = Arc::new(PostService::new(
            post_repo.clone(),
            media_repo.clone(),
            hidden_repo.clone(),
            tag_repo.clone(),
            collection_repo.clone(),
        ));
        let home = Arc::new(HomeService::new(
            media_repo.clone(),
            post_repo.clone(),
            post.clone(),
            collection.clone(),
            auto_collection.clone(),
        ));
        let search = Arc::new(SearchService::new(
            collection.clone(),
            post.clone(),
            auto_collection.clone(),
        ));
        let tv = Arc::new(TvService::new(
            media_repo.clone(),
            post_repo.clone(),
            collection_repo.clone(),
        ));

        // 扫描与后台任务
        let known_hashes = crate::service::hash::new_known_hashes();
        let scanner = Arc::new(ScannerService::new(
            config.clone(),
            media_repo.clone(),
            trash_repo.clone(),
            live.clone(),
            proxy.clone(),
            thumbnail.clone(),
            ffmpeg,
            auto_tag.clone(),
            auto_collection.clone(),
            known_hashes.clone(),
        ));
        let watcher = Arc::new(WatcherService::new(config.clone(), scanner.clone()));
        let upload = Arc::new(UploadService::new(
            config.clone(),
            media_repo.clone(),
            known_hashes,
        ));
        let backup = Arc::new(BackupService::new(config.clone(), pool.clone()));
        let interaction = Arc::new(InteractionService::new(
            interaction_repo,
            media_repo.clone(),
            post_repo.clone(),
            hidden_repo.clone(),
        ));
        let similar = Arc::new(SimilarService::new(media_repo.clone()));
        let write_limiter = Arc::new(WriteRateLimiter::new(config.write_rate_per_min));
        let watch = Arc::new(WatchService::new());

        Self {
            auth,
            backup,
            media,
            post,
            collection,
            tag,
            hidden,
            auto_tag,
            auto_collection,
            home,
            search,
            tv,
            trash,
            scanner,
            watcher,
            proxy,
            live,
            upload,
            thumbnail,
            interaction,
            similar,
            write_limiter,
            watch,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub pool: SqlitePool,
    pub services: Arc<Services>,
    /// 前端资源来源：嵌入二进制（默认）或磁盘目录（SHIGUANG_WEB_DIR）
    pub web: Arc<WebAssets>,
}

impl AppState {
    /// 装配全局状态。只在启动时（`bootstrap::lifecycle::build_state`）调用一次；
    /// 之后每个请求 clone 一份 `AppState`（`Arc` 引用计数 +1，开销很小）。
    ///
    /// 不变量：`WebMode::Static` ⇒ `web_dir` 一定为 `Some`——由 `Config::from_env`
    /// （static 模式解析时校验目录存在）和 `Config::for_test` 共同保证，
    /// 所以这里用 `expect` 直接断言。这是整个 `src/` 非测试代码里唯一一处 `expect`。
    pub fn new(config: Arc<Config>, pool: SqlitePool) -> Self {
        let web = Arc::new(match config.web_mode {
            WebMode::Static => {
                WebAssets::Dir(config.web_dir.clone().expect("Static 模式必须配置 web_dir"))
            }
            WebMode::Embed => WebAssets::Embedded,
        });
        let services = Arc::new(Services::new(config.clone(), pool.clone()));
        Self {
            config,
            pool,
            services,
            web,
        }
    }
}
