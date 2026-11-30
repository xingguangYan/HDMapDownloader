# HD 高清地图下载器 v4.3

多源高清瓦片下载 · 行政矢量选区 · 公开影像(Sentinel/Landsat)波段检索下载 · AI 自然语言操作 · 数据中心检索 · 中英双语

- 网页版: https://xingguangyan.github.io/HDMapDownloader/ (打开 `web.html` 或 `index.html`)
- 桌面版: 双击 `HDMapDownloader.exe` (Windows, Rust + egui, 内嵌中文字体不乱码)
- 联系: xingguangyan0703@gmail.com

## v4.3 新增

- **栅格格式自选**: 下载影像时可选 瓦片包 PNG(ZIP) / 合并大图 PNG / 合并大图 JPEG / GeoTIFF(带 EPSG:4326 地理参考)；合并导出自动选取最高合适缩放级别(上限 576 块 / 6144px)
- **矢量格式自选**: 行政矢量下载可选 GeoJSON / Shapefile(.shp+.shx+.dbf+.prj) / KML / CSV(含 WKT)，浏览器与桌面端均支持
- **矢量弹窗自动关闭**: 选择 国家/省/市/县 后弹窗自动关闭并开始下载
- **桌面端界面优化**: 分区标题着重显示、底部全局状态栏、格式下拉框、按钮标签随格式动态变化

## v4.2 新增

- **矢量点选下载**: 矢量模式下直接点击地图任意位置，反向地理定位后弹出窗口，选择 国家 / 省 / 市 / 县(区) 四级行政边界，确认即下载该级 GeoJSON 矢量
- **使用说明**: 地图右上角「❓ 使用说明」按钮，打开 8 步使用向导(中英双语)
- **全部清除修复**: 多边形点与临时图层现在会被真正从地图移除(此前仅清除引用，界面残留)
- **谷歌混合源修正**: 谷歌混合(影像+地名) 改用 mt0~3.google.com 并明确标注「需科学上网/镜像」
- **Sentinel-2 无云镶嵌 2020**: EOX s2cloudless-2020 全球无云镶嵌(实测 z4-z12 稳定)

## v4.1 功能(v4.0)

1. **多源高清瓦片**: Esri / 谷歌卫星(需科学上网) / 高德卫星影像 / OpenStreetMap / CartoDB / OpenTopoMap / EOX Sentinel-2 无云镶嵌 / NASA GIBS Blue Marble / MODIS / VIIRS / HLS(Landsat, Sentinel-2) / 天地图(填 tk) / Planet(填 Key) / 自定义源
2. **选区工具**: 矩形框选 / 多边形(≥3 点双击结束) / 点选(±0.005 度)
3. **矢量 / 影像双模式**: 矢量模式下点击行政区矢量即选中并提示下载 GeoJSON; 影像模式下点击矢量设为检索范围
4. **行政矢量**: DataV 行政区划(国家/省/市/县)，地名或 6 位 adcode 定位
5. **公开影像检索 (STAC)**: Sentinel-2 L2A / Landsat 8/9 C2 L2 / Sentinel-1 GRD / Copernicus DEM 90m; 检索前先提示选择时间范围与云量上限; 场景列表含日期/云量/平台/波段; Sentinel-2 波段(COG) 可直接勾选下载
6. **AI 助手**: 右栏填入 OpenAI 兼容 Base URL/Key/模型，自然语言(如「帮我下载杭州市 2024-06 云量≤10% 的 Sentinel-2 B02/B03」)自动选址/检索/下载，Key 仅存本机
7. **数据中心**: 直接检索 Zenodo / NASA Earthdata / Copernicus 公开元数据并给链接; OpenTopography / USGS EarthExplorer / GEE 标注账号要求
8. **GEE 数据集目录**: 18 个 Google Earth Engine 常用数据集(时间范围 + 官方 catalog / Code Editor 链接)
9. **登录后接入**: 中科星图/长光等平台登录后，粘贴其瓦片 URL 模板(含 {z}/{x}/{y}，{key} 占位)即接入地图
10. **中英双语**: 网页与桌面端一键 中/EN 切换
11. **数据门户入口**: 中科星图/长光吉林一号/资源卫星中心/Copernicus/USGS(注册下载原始数据)

## 说明

- 免 Key 数据源已实测连通; 需 Key 源请在界面填入 tk / API Key 后使用
- 数据所有权归各服务商，请遵守对应许可条款(界面内已标注)
- 桌面端内嵌 Noto Sans SC(OFL) 中文字体，无中文字体的系统也不乱码
- 打赏: 软件底部「请作者喝杯咖啡」
