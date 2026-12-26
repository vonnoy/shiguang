// 手机访问二维码卡片：给每个局域网地址展示一个二维码，手机扫码即可打开拾光。
// qrs 是「url → dataURL」映射，由 AdminData 统一生成（生成失败时该地址显示「生成中…」）。
import type { HealthOverview } from '../../../../api/types'

export function QrCard({ health, qrs }: { health: HealthOverview; qrs: Record<string, string> }) {
  return (
    <section className="admin-card glass">
      <div className="admin-card__head">
        <span className="admin-card__title">手机访问二维码</span>
      </div>
      {health.lan_urls.length === 0 ? (
        <div className="admin-empty">未检测到局域网地址；请确认本机已连接家庭网络。</div>
      ) : (
        <div className="qr-grid">
          {health.lan_urls.map((url) => (
            <div key={url} className="qr-card">
              {qrs[url] ? (
                <img src={qrs[url]} alt={`${url} 二维码`} />
              ) : (
                <div className="qr-card__loading">生成中…</div>
              )}
              <a className="qr-card__url" href={url} target="_blank" rel="noreferrer">
                {url}
              </a>
            </div>
          ))}
        </div>
      )}
      <p className="admin-hint">
        HTTPS 地址使用自签证书，手机首次访问需要信任证书；HTTP 地址可直接访问。
      </p>
    </section>
  )
}
