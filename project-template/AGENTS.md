---
summary: 定义 ManaKit 嵌入模板的权属、双语路径一致性、占位符与渲染验证规则。
read_when:
  - 修改 project-template 下的模板或项目占位符
  - 验证内嵌模板路径、语言一致性与生成项目的文档检查
---

# 模板维护规则

本目录是 `manakit` 构建时嵌入的模板唯一来源。

- `common/` 保存英语根规则、Gemini 入口、忽略规则及目录标记；`zh/`、`en/` 保存对应语言文档。
- Markdown 模板使用 `.md.tmpl` 后缀；构建脚本和外部模板加载器移除末尾 `.tmpl`，生成 `.md`。本规则文件不参与嵌入。
- `zh/` 与 `en/` 的渲染后相对路径集合须一致，且与 `common/` 不相交；禁止渲染路径冲突。
- 仅保留八个项目占位符：`<Project Name>`、`<Project Type>`、`<Project Description>`、`<Tech Stack>`、`<Documentation Language>`、`<User Identity>`、`<Review Method>`、`<Merge Policy>`。
- 保留任务局部占位符，如 `<dimension>`、`<type>`、`<branch-or-workpack>`，供下游项目维护。
- 遵循 `MITNC-1.0`，默认由 Gemini 与 Codex 交叉审查；不加入个人身份、本机绝对路径或凭据。
- 保持根 `AGENTS.md` 模板为英语，中英文文档按目录语言维护；相对链接指向渲染后路径。
- 完成 CLI 后运行 `cargo test` 验证双语及自定义语言流程，并在仓库和生成项目运行无排除参数的 `manakit check`、`managit check`。
