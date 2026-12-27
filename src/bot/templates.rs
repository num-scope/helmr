//! Local templates create an editable draft and never start a job.
use super::*;

const TEMPLATES: &[(&str, &[(&str, &str)])] = &[
    (
        "开发",
        &[
            (
                "代码审查",
                "审查当前变更，按影响列出可能的回归、相关文件和验证步骤。",
            ),
            (
                "故障定位",
                "根据报错、日志与相关实现列出可验证的原因，先给最小复现步骤。",
            ),
            (
                "重构建议",
                "找出难维护的边界和重复逻辑，提出保持行为不变的渐进修改。",
            ),
            (
                "架构导览",
                "沿真实调用链说明模块职责、数据流和扩展点，标注源码位置。",
            ),
            (
                "接口评审",
                "对照调用方和实现，从兼容性、错误处理与命名给出评审意见。",
            ),
            (
                "性能分析",
                "指出值得测量的热点、相应指标与基准方法，区分实测结果与推断。",
            ),
        ],
    ),
    (
        "质量与交付",
        &[
            (
                "测试设计",
                "根据改动选择少量有区分度的边界场景，列出步骤和预期结果。",
            ),
            (
                "构建诊断",
                "根据构建输出识别首个失败点，区分连带报错并给出复验步骤。",
            ),
            (
                "回归检查",
                "对照本次变更与已有行为，按用户影响排序列出回归风险。",
            ),
            (
                "依赖维护",
                "核对清单和锁文件，解释依赖变动对构建、版本和兼容性的影响。",
            ),
            (
                "发布检查",
                "核对版本、迁移、测试与回滚说明，列出发布前尚未验证的事项。",
            ),
            (
                "更新日志",
                "把本次变更按新增、修复和兼容性整理成面向使用者的更新说明。",
            ),
        ],
    ),
    (
        "项目协作",
        &[
            (
                "项目简报",
                "汇总项目近期变更、待决定事项和阻塞，说明信息来源与统计范围。",
            ),
            (
                "每日计划",
                "根据上下文列出今天最值得做的三件事、顺序和完成条件。",
            ),
            (
                "需求梳理",
                "把需求整理成用户情境、约束、验收标准和仍需回答的问题。",
            ),
            (
                "问题分类",
                "按影响、复现条件和相关模块整理问题，标注疑似重复项。",
            ),
            (
                "任务拆解",
                "把目标拆为可独立验证的步骤，标明依赖和每一步的交付结果。",
            ),
            (
                "交接笔记",
                "汇总已做决定、涉及文件、验证结果和接手人可直接开始的下一步。",
            ),
        ],
    ),
    (
        "文档与体验",
        &[
            (
                "文档校对",
                "对照实现检查文档，标出失效的示例和需要更新的说明。",
            ),
            (
                "上手指南",
                "从新使用者视角编写最短可复现的入门流程，标明环境前提。",
            ),
            (
                "界面评审",
                "从层级、密度、交互反馈和小窗口可用性分析界面并给出改进方法。",
            ),
            (
                "无障碍检查",
                "检查键盘路径、焦点顺序、控件名称与不依赖颜色的状态反馈。",
            ),
            (
                "翻译润色",
                "按目标读者调整表达，保持术语、代码和占位符一致。",
            ),
            (
                "决策记录",
                "整理选择背景、备选方案、证据与取舍，明确尚未确认的假设。",
            ),
        ],
    ),
];

#[derive(Default)]
pub(super) struct Gallery {
    search: ResultSearch,
    group: usize,
}

impl Gallery {
    pub(super) fn show(&mut self, ui: &mut Ui, m: &Model) -> Option<Intent> {
        let mut action = None;
        let t = ui.theme();
        ui.row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                self.search.input(ui, "搜索机器人模板", "搜索名称或用途");
                let label = if self.group == 0 {
                    "全部分类"
                } else {
                    TEMPLATES[self.group - 1].0
                };
                let trigger = ui
                    .button(label)
                    .icon_end(I::ChevronDown)
                    .outline()
                    .response();
                ui.dropdown_menu(&trigger).children(|ui| {
                    for (i, label) in std::iter::once("全部分类")
                        .chain(TEMPLATES.iter().map(|v| v.0))
                        .enumerate()
                    {
                        let item = ui.menu_item(label);
                        let item = if self.group == i {
                            item.icon(I::Check)
                        } else {
                            item
                        };
                        if item.clicked() {
                            self.group = i;
                            self.search.cursor = None;
                        }
                    }
                });
                if ui
                    .button("空白创建")
                    .ghost()
                    .icon(I::Plus)
                    .small()
                    .clicked()
                {
                    action = Some(Intent::Edit(Preset::default()));
                }
            });
        let height = list_height(ui);
        let terms = self.search.query.trim().to_lowercase();
        ui.key((self.group, &terms), |ui| {
            ui.scroll()
                .w_fill()
                .max_h(height)
                .scrollbar_gutter()
                .children(|ui| {
                    let mut any = false;
                    for (i, &(group, templates)) in TEMPLATES.iter().enumerate() {
                        if self.group > 0 && self.group != i + 1 {
                            continue;
                        }
                        let mut first = true;
                        for &(name, purpose) in templates {
                            let content = format!("{group} {name} {purpose}").to_lowercase();
                            if !terms.split_whitespace().all(|term| content.contains(term)) {
                                continue;
                            }
                            if first && self.group == 0 {
                                ui.text(group).type_style(d::CAPTION).muted();
                            }
                            first = false;
                            any = true;
                            let active = self.search.next();
                            let (_, row) = ui
                                .row()
                                .w_fill()
                                .gap(space::MD)
                                .items_center()
                                .p(space::SM)
                                .rounded(d::radius::ROW)
                                .bg(t.accent.alpha(if active { 0.10 } else { 0. }))
                                .hover(|s| s.bg(t.accent.alpha(0.08)))
                                .children_with_response(|ui| {
                                    ui.icon([I::Code, I::Checklist, I::Users, I::FileText][i])
                                        .size(d::ICON)
                                        .text_color(t.muted_foreground);
                                    ui.column().w_fill().gap(space::XXS).children(|ui| {
                                        ui.text(name).type_style(d::CONTROL).font_medium();
                                        ui.text(purpose).w_fill().type_style(d::CAPTION).muted();
                                    });
                                    ui.icon(I::ChevronRight)
                                        .size(d::STATUS_ICON)
                                        .text_color(t.muted_foreground);
                                });
                            if self.search.picked(ui, &row, active) {
                                action = Some(Intent::Edit(Preset {
                                    name: name.into(),
                                    instructions: purpose.into(),
                                    ..Preset::default()
                                }));
                            }
                        }
                    }
                    if !any {
                        ui.text("没有匹配的模板").muted().type_style(d::LABEL);
                    }
                    if terms.is_empty() && self.group == 0 && !m.prefs.bots.is_empty() {
                        ui.text("导入旧预设").type_style(d::CAPTION).muted();
                        for old in &m.prefs.bots {
                            if ui.button(&old.name).outline().w_fill().clicked() {
                                action = Some(Intent::Edit(Preset {
                                    id: String::new(),
                                    revision: 0,
                                    ..old.clone()
                                }));
                            }
                        }
                    }
                })
        });
        action
    }
}
