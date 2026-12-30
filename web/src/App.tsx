import { lazy, type ReactNode, Suspense } from 'react'
import { BrowserRouter, Route, Routes, useLocation } from 'react-router-dom'
import { ErrorBoundary } from './components/ErrorBoundary'
import { HideProvider } from './components/HideProvider'
import { MobileTabBar } from './components/MobileTabBar'
import { ViewerGate } from './components/ViewerGate'
import { AutoCollectionPage } from './pages/AutoCollectionPage'
import { CollectionPage } from './pages/CollectionPage'
import { PostPage } from './pages/PostPage'
import { Timeline } from './pages/Timeline'
import { UploadQueueProvider } from './pages/upload/UploadQueueContext'

// 体积较大 / 非首屏页面按需加载
const MediaDetailPage = lazy(() =>
  import('./pages/MediaDetail').then((m) => ({ default: m.MediaDetailPage })),
)
const AdminPage = lazy(() => import('./pages/Admin').then((m) => ({ default: m.AdminPage })))
const TvPage = lazy(() => import('./pages/TvPage').then((m) => ({ default: m.TvPage })))
const WatchPage = lazy(() => import('./pages/WatchPage').then((m) => ({ default: m.WatchPage })))
const UploadPage = lazy(() => import('./pages/UploadPage').then((m) => ({ default: m.UploadPage })))
const FamilyPage = lazy(() => import('./pages/FamilyPage').then((m) => ({ default: m.FamilyPage })))

/** 路由级错误边界：按路径重置，某一页渲染出错时导航到其它页面即可恢复，不必整页刷新。 */
function RouteBoundary({ children }: { children: ReactNode }) {
  const location = useLocation()
  return <ErrorBoundary key={location.pathname}>{children}</ErrorBoundary>
}

/** 普通浏览者界面外壳：隐藏/提示上下文 + 手机底部导航（/tv 电视模式不走这里） */
function MainShell() {
  return (
    <>
      <div className="app">
        <a className="skip-link" href="#main-content">
          跳到主要内容
        </a>
        <HideProvider>
          <RouteBoundary>
            <Suspense fallback={null}>
              <Routes>
                <Route path="/" element={<Timeline />} />
                <Route path="/media/:id" element={<MediaDetailPage />} />
                {/* 浏览者看到的是"合集"小专题；dimension 只是路由里用来区分同名标签的键 */}
                <Route path="/collections/:dimension/:value" element={<CollectionPage />} />
                <Route path="/auto-collections/:id" element={<AutoCollectionPage />} />
                <Route path="/posts/:id" element={<PostPage />} />
                {/* 整理者后台：隐藏路由，前台不放链接 */}
                <Route path="/admin" element={<AdminPage />} />
                {/* 多端上传（手机相册/相机、电脑文件/文件夹、拖拽） */}
                <Route path="/upload" element={<UploadPage />} />
                {/* 家庭：家庭片单 + 家庭动态 */}
                <Route path="/family" element={<FamilyPage />} />
                <Route path="*" element={<Timeline />} />
              </Routes>
            </Suspense>
          </RouteBoundary>
        </HideProvider>
        <MobileTabBar />
      </div>
    </>
  )
}

export default function App() {
  return (
    <BrowserRouter>
      {/* 上传队列挂在 ViewerGate 外层：ViewerGate 在切页 / 访客口令检查期间会暂时返回 null，
          放在里面会导致 Provider 被卸载、上传被中止并触发 DELETE 取消分片会话 */}
      <UploadQueueProvider>
        <ViewerGate>
          <Suspense fallback={null}>
            <Routes>
              {/* 客厅电视模式（独立全屏，无光标/隐藏弹层） */}
              <Route path="/tv" element={<TvPage />} />
              {/* 一起看手机端（遥控器 / 跟看）：/watch/:code#k=控制密钥 */}
              <Route path="/watch/:code" element={<WatchPage />} />
              <Route path="*" element={<MainShell />} />
            </Routes>
          </Suspense>
        </ViewerGate>
      </UploadQueueProvider>
    </BrowserRouter>
  )
}
