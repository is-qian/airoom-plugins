# 发布和升级

[English](release.md) · **简体中文** · [文档](../README_zh.md#文档)

## 发布者配置

为仓库启用 GitHub Actions，配置受保护的 plugin-release 环境，限制发布标签和审批人。在该环境的 Actions secret `PLUGIN_SIGNING_PEM` 中配置与 [release.pub](../release.pub) 对应的 Ed25519 PEM 私钥。私钥保存在仓库之外，禁止写入代码、日志、构建产物和 PR。签名步骤会用仓库公钥回验，密钥缺失或不匹配时停止发布。普通分支构建和 PR 不使用签名私钥。

使用支持 GitHub 安装的 airoom 时，自己开发的通用插件可直接从本地导入未签名开发包并确认。独立发布时，在自己的插件仓库配置自己的 Ed25519 公钥和签名私钥。以下命令仅在独立副本中执行，会写入 `release.pub`。不要覆盖官方仓库或其他作者的密钥。

```sh
umask 077
export PLUGIN_SIGNING_KEY="$HOME/.config/airoom-dev/extensions.pem"
mkdir -p "$(dirname "$PLUGIN_SIGNING_KEY")"
test -e "$PLUGIN_SIGNING_KEY" || openssl genpkey -algorithm Ed25519 -out "$PLUGIN_SIGNING_KEY"
openssl pkey -in "$PLUGIN_SIGNING_KEY" -pubout -out release.pub
openssl pkey -pubin -in release.pub -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n'
```

签名打包时脚本会在 `catalog.json` 和 `plugin.json` 外层写入 `publicKey`。请向用户提供最后一行输出的公钥以便核对。将签名目录及其列出的归档发布至同一 GitHub Release，用户在扩展中心输入仓库链接即可安装。更新时保持仓库、插件 ID 和签名密钥一致，递增插件版本并发布新标签。官方目录继续使用宿主内置信任配置。旧版宿主需要先升级。

## GitHub Actions

[plugins.yml](../.github/workflows/plugins.yml) 在 PR 中只验证改动涉及的插件和共享库使用方。SDK、工具链或锁文件变更时全量验证。main 推送、手动运行及版本标签始终执行全量测试、打包、握手与跨平台合并。推送以 `v` 开头的标签会触发发布任务。[打包脚本](../tooling/package-plugins.py) 仅接受 `vX.Y.Z` 格式的稳定标签。发布任务下载同一轮的构建产物，签名并生成归档，不执行插件二进制。标签对应整批目录快照，插件分别使用各自的版本。

1. 提高有变化的插件版本，提交锁文件和测试。公共 SDK 或共用面板改动时提高所有受影响的插件版本。
2. 合并评审通过的修改，确认 main 构建成功。在批准发布后创建并推送一个新标签。不要覆盖旧标签或重复使用已发布版本。
3. Release 应包含 catalog.json 及各插件在每个支持平台上的独立压缩包。核对签名、摘要和文件大小。公共客户端需要可匿名读取的发布源，私有仓库应另外提供受信任的可访问镜像。
4. 使用前一个已安装版本验证升级、禁用状态保留、异常下载和离线启动。修复已发布问题时使用更高版本重新发布。

Linux x86_64 和 Apple Silicon 分别在原生环境构建。macOS 26 执行硬件测试并核验 Mach-O 签名。打包任务将解包产物放在 `target/builds/<platform>/<id>/`。将 `PLUGIN_SIGNING_KEY` 和 `RELEASE_TAG` 从环境中移除后，可运行 `python3 tooling/package-plugins.py --from-builds target/builds` 核对合并结果。缺少平台、二进制格式错误或文件摘要改变时必须失败。受保护的发布任务会再次合并，逐包签名并签发同一份目录。插件发布者签名、Apple Developer ID 签名和公证是独立流程。

## 扩展中心

宿主请求 `<releases>/latest/download/catalog.json`。默认来源为官方主仓库同属的 airoom-plugins 仓库。管理员可在宿主进程设置 `AIROOM_PLUGIN_RELEASES` 指向 HTTPS 镜像的 releases 根地址。切换来源不会更改受信任密钥。目录最多 512 KiB、256 项，签名外层格式见[接口](api_zh.md)。payload 内含 schema=1、tag 和 plugins 数组。每个条目包含 id、title、description、version、api、panelApi、platform、asset、size 和 sha256。asset 是文件名，size 为字节数。

客户端只显示兼容条目，按目录中固定的标签从 `<releases>/download/<tag>/<asset>` 下载。网络故障保留已验签的缓存，缓存只记录元数据，离线安装还需本地包。宿主核验归档大小、摘要、清单签名和文件，在临时目录握手成功后切换。升级要求安装所在文件系统支持原子交换。Linux 使用 `RENAME_EXCHANGE`，Apple Silicon 使用 `RENAME_SWAP`，失败时保留原版。已禁用插件升级后仍禁用，启用中的会话会重启。需要回到旧版时，保存工作并卸载后手动安装支持面板 API 2 的可信包。
