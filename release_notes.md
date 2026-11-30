# HD Map Downloader v4.3

## v4.3 更新

- **栅格格式自选**: ZIP 瓦片包 / 合并 PNG / JPEG / GeoTIFF(EPSG:4326, 自写编码器, PIL/pyshp 校验通过)
- **矢量格式自选**: GeoJSON / Shapefile(shp+shx+dbf+prj 打包 zip) / KML / CSV(含 WKT, UTF-8 BOM)
- **矢量弹窗自动关闭**: 选择下载级别后自动关闭弹窗
- **桌面端界面优化**: 分区标题、底部状态栏、格式下拉框、动态按钮标签；内嵌中文字体不乱码
- **SHP 修正**: SHX 记录偏移改为 16 位字单位(100 字节 = 50 字)，QGIS/pyshp 读取正常

# HD Map Downloader v4.2

## v4.2 更新

- **矢量点选下载**: 矢量模式点击地图任意位置 -> 反向地理定位(BigDataCloud 免Key) -> 弹窗选择 国家/省/市/县 四级边界 -> 下载该级 GeoJSON(桌面端同步支持)
- **使用说明按钮**: 地图右上角「❓ 使用说明」，8 步向导(中英双语，桌面端同款)
- **全部清除修复**: 多边形模式下的顶点标记与虚线现在会被完全清除(此前仅清除引用导致残留)
- **谷歌混合修正**: url 改为 mt0~3.google.com 并标注需科学上网/镜像，失败时界面提示替代源
- **EOX s2cloudless-2020 保留**: 实测 z4-z12 瓦片 200 OK，此前的无法显示为网络瞬时问题

# HD Map Downloader v4.1

## v4.1 更新

- **中文乱码彻底修复**: 桌面端内嵌 Noto Sans SC(OFL) 中文字体并修正字体注册，任何 Windows(即使无中文字体)都不再乱码
- **矢量 / 影像双模式**: 左侧切换「影像模式 / 矢量模式」；矢量模式下点击行政区矢量即选中并提示下载 GeoJSON
- **全部清除**: 一键清掉选区 / 矢量 / 足迹 / 场景 / 多边形点
- **数据中心**: 直接检索 Zenodo / NASA Earthdata / Copernicus 三平台公开元数据并给出打开链接；OpenTopography / USGS EarthExplorer / GEE 给出账号说明
- **GEE 数据集目录**: 18 个 Google Earth Engine 常用数据集(含时间范围与官方 catalog / Code Editor 链接)
- **谷歌卫星影像**: 明确标注需科学上网 / 镜像访问(国内直连不可达)
- 检索并行化 + 单平台 12 秒超时保护，一个平台故障不影响其它结果

## v4.0

- 矩形/多边形/点选 三种选区工具(网页 + 桌面)
- 行政矢量: DataV 国家/省/市/县边界，点击要素选区，导出 GeoJSON
- 公开影像 STAC 检索: Sentinel-2 L2A / Landsat C2 L2 / Sentinel-1 GRD / COP-DEM 90m; 检索前提示时间范围与云量; 场景足迹绘制; Sentinel-2 波段 COG 直连下载
- AI 助手: OpenAI 兼容接口，自然语言 -> 自动选址/检索/下载波段
- 登录后接入自定义源(中科星图/长光等瓦片 URL 模板)
- 中英双语 UI
- 底部联系: xingguangyan0703@gmail.com; 打赏二维码
