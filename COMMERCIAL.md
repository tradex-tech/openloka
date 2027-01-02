# OpenLoka Dual-Licensing & Commercial Editions

OpenLoka is developed and copyright-owned by **Tradex CO., LTD. (躍創科技股份有限公司)** under a **Dual-Licensing (AGPL-3.0 + Commercial License) & Open-Core** model.

1. **Community Open-Source Edition (`AGPL-3.0-only`)**: 100% free for personal use, developers, students, researchers, and open-source projects under the **[GNU Affero General Public License v3.0](LICENSE)** (subject to **[TRADEMARK.md](TRADEMARK.md)**). Any third party that distributes modified builds, preloads modified software onto hardware, or offers network/SaaS services running modified OpenLoka code **must disclose the complete corresponding source code of the entire derivative work under `AGPL-3.0-only`**.
2. **Tradex Commercial Editions (Enterprise & OEM / White-Label)**: Organizations, hardware OEMs, system integrators (SIs), and ISVs that require **closed-source commercial distribution rights (exemption from AGPL-3.0 copyleft obligations)**, **commercial hardware preloading**, **white-label rebranding**, or **air-gapped enterprise governance modules** may purchase a commercial license directly from Tradex CO., LTD.

| Capability & Licensing | **Community Edition** *(This Repo)* | **Enterprise Edition** *(Commercial)* | **OEM / AI PC White-Label** *(Commercial)* |
| :--- | :--- | :--- | :--- |
| **Local LLM Runtime, Local Studio 2.0, Personal 3-Tier RAG & Local API Gateway** | Included (100% free, zero telemetry) | Included | Included (modular tab customization) |
| **Exemption from AGPL-3.0 Copyleft & Commercial Resale / SI Delivery Rights** | Must open-source entire derivative work under `AGPL-3.0-only`; no branded resale ([TRADEMARK.md](TRADEMARK.md)) | Commercial closed-source deployment & internal enterprise integration rights | Full commercial hardware preload & closed-source white-label distribution rights |
| **Offline Ed25519 Licensing & Air-Gapped Zero-Packet Policy Lockdown** | — | Offline Ed25519 license + Windows `HKLM` GPO / Intune MDM signed policy enforcement | Factory offline policy presets supported |
| **Department Shared Read-Only `.loka-kb` Mounts & NAS/SMB Local SSD Caching** | Personal `.loka-kb` export included | Signed NAS/SMB auto-mounts, local SSD staging & cross-source hybrid reranking | Preloaded product / vertical `.loka-kb` packs |
| **Tamper-Evident SHA-256 Hash-Chained Compliance Audit Logs & `.zip` Export** | — | `MetadataOnly` (zero plaintext) / `FullContent` rotating hash chain & verifier CLI | Optional |
| **Multi-User `ProgramData` Zero-Copy Seed Preloading & Full White-Label Rights** | — | Internal enterprise branding options | Custom brand identity, icons, Bundle ID, ports & zero-attribution white-label rights |
| **License** | **[GNU AGPL v3.0 (`AGPL-3.0-only`)](LICENSE)** | **Tradex Commercial Enterprise License** | **Tradex Commercial OEM License** |

---

## 雙重授權與版本矩陣：社群開源版 / 企業治理版 / OEM 白牌預載版

OpenLoka 由 **躍創科技股份有限公司（Tradex CO., LTD.）** 開發並保有完整著作權，採用 **「AGPL-3.0 開源 ＋ 商業雙重授權（Dual-Licensing）」結合 Open-Core** 模式：

1. **Community 社群開源版（`AGPL-3.0-only`）**：個人使用者、開發者與學術研究可 **100% 免費下載與離線自用**，原始碼依 **[GNU Affero General Public License v3.0](LICENSE)** 開放（商標規範請見 **[TRADEMARK.md](TRADEMARK.md)**）。依 `AGPL-3.0` 規定，任何第三方若修改本軟體並對外散佈（含換皮軟體、硬體預載出貨或專案交付），或透過網路提供基於修改版之服務，**必須將整個衍生產品之完整原始碼同樣以 `AGPL-3.0-only` 免費公開**。
2. **Tradex 商業授權版本（Enterprise 企業版 ／ OEM 白牌預載版）**：若企業、系統整合商（SI）、獨立軟體商（ISV）或硬體製造商希望**免除 AGPL-3.0 原始碼強制開源義務（進行閉源商用、商業專案交付或客製整合）**、**進行商業電腦硬體預載銷售**、**合法換皮白牌出貨**，或啟用**企業內網氣隙管控模組**，須向躍創科技取得商業授權。

| 功能與授權維度 | **Community 社群開源版**（本倉庫） | **Enterprise 企業治理版**（商業授權） | **OEM / AI PC 白牌預載版**（商業授權） |
| :--- | :--- | :--- | :--- |
| **核心本地推理、Local Studio 2.0、個人三軌 RAG 與本地 API 網關** | 完整內建（100% 免費、零遙測） | 完整內建 | 完整內建（可依硬體規格裁切模組） |
| **免除 AGPL-3.0 開源傳染義務與商業預載／專案銷售權** | 衍生散佈或網路服務須 100% 以 `AGPL-3.0` 開源；禁止冒名轉售（[TRADEMARK.md](TRADEMARK.md)） | 享有商業閉源整合與企業內部受控部署授權 | 享有合法硬體出廠預載銷售與完整閉源白牌散佈授權 |
| **離線數位簽章授權與內網氣隙（Air-Gapped）零外連強制鎖定** | — | Ed25519 離線授權 ＋ `HKLM` GPO / Intune MDM 簽章策略強制管控 | 支援出廠預設離線策略鎖定 |
| **部門共享唯讀知識包（`.loka-kb`）與 NAS/SMB 本機 SSD 快取掛載** | 支援個人專案匯出 `.loka-kb` | 支援內網 NAS 自動簽章掛載、本機 SSD 快取與個人＋部門跨源混合精排 | 支援出廠預載專屬產品／行業知識庫 |
| **防篡改 SHA-256 雜湊鏈合規稽核日誌與 `.zip` 稽核匯出** | — | `MetadataOnly`（零明文）／`FullContent` 雙模式輪替雜湊鏈與驗鏈工具 | 選配 |
| **多帳號 `ProgramData` 零複製引擎／模型預載與完全去品牌白牌授權** | — | 企業內部部署支援（保留或客製企業識別） | 獨立品牌名稱、圖示、Bundle ID、預設埠與免歸屬聲明之完整白牌商業授權 |
| **適用授權條款** | **[GNU AGPL v3.0 (`AGPL-3.0-only`)](LICENSE)** | **Tradex Commercial Enterprise License** | **Tradex Commercial OEM License** |

---

## License & Trademarks / 授權與商標聲明

- **Community Open-Source License**: OpenLoka Community Edition in this public repository is licensed under the **[GNU Affero General Public License v3.0 (`AGPL-3.0-only`)](LICENSE)**. See **[NOTICE](NOTICE)** for copyright and dual-licensing notices.
- **Commercial Dual-License & Proprietary Modules**: Closed-source commercial redistribution, commercial hardware preloading, white-label rebranding, and proprietary **OpenLoka Enterprise / OEM** modules are licensed exclusively under separate written commercial agreements with **Tradex CO., LTD.** and are not granted under `AGPL-3.0-only`.
- **Trademarks**: **OpenLoka**, **Tradex**, and **躍創科技** are trademarks of **Tradex CO., LTD. (躍創科技股份有限公司)**. See **[TRADEMARK.md](TRADEMARK.md)** for mandatory brand usage and anti-resale rules.

## Contact / 商務授權聯繫

For **OpenLoka Enterprise** POCs, **Commercial Dual-License** inquiries, or **OpenLoka OEM** hardware / system-integrator partnerships:

- **Website**: https://www.tradex-tech.com/
- **Email**: [service@tradex-tech.com](mailto:service@tradex-tech.com)
- **Phone**: `+886-2-7742-0441` (`02-7742-0441`)
