# 渲染写出哪些文件、怎么读

每次渲染写三个同名文件，点击另写一个记录。都是一次性证据，写到环境变量 `RENDERKIT_OUT` 指的目录，不进仓库。xcodebuild 要用环境变量 `TEST_RUNNER_RENDERKIT_OUT` 传；写成命令参数传不进测试进程（实测）。

| 文件 | 是什么 | 用来 |
| --- | --- | --- |
| `<页面>@<变体>.png` | 画出来的图 | 和设计或要求对照样子 |
| `<页面>@<变体>.views.jsonl` | 每行一个 UIKit 视图实际用的值 | 和设计变量逐项对字号、颜色、图标 |
| `<页面>@<变体>.json` | 可访问性元素和测量值 | 定位、判断截断和对比度、确认画出来了 |
| `<页面>@<变体>.<动作>.interaction.json` | 一次点击的记录 | 证明点成了、只改了该改的 |

## `.views.jsonl`

`kind` 类名、`text` 文字、`fonts` 和 `colors`（一段文字里有几种就列几种）、`line_height`、`image` 图片名、`background`、`radius`、`border`、`alpha`（连同外层一共多透明，不透明时没有）、`frame`（窗口坐标 `[x, y, 宽, 高]`，pt）。颜色带 `*` 的超出了 sRGB，写的是最接近的值；`@0.5` 是颜色自己的透明度。代码先设一个值、后面又被盖掉的，这里是盖掉之后的。直接画在图层上的内容和 SwiftUI 的文字不在里面；`image` 是 `(unnamed)` 说明图不是按名字取的，只能看图认。

## `.json`

| 字段 | 含义 |
| --- | --- |
| `renderable`、`reason` | false：没画出来，原因在 `reason`。算检查出错，不算过 |
| `hosted`、`capture` | 有没有宿主 App、怎么截的图；`layer.render` 时留意假竖线和毛玻璃 |
| `variant` | 深浅色、字号、方向、背景，确认看的是哪种样子 |
| `rows`、`elements[].row` | 屏幕内的列表行；大字号会把后面的行挤出屏幕，要看的行先数一下在不在 |
| `elements[]` | 每个元素的 `id`、`label`、`traits`、`frame` |
| `text.truncated`、`breaks_word` | 文字放不下、单词被拆开 |
| `text.foreground`、`background`、`contrast` | 从像素里测的颜色和对比度；`background_drawn` 是 false 时没有底色，测不了 |
| `text.line_through` | 整段文字有没有划掉；测不出来时没有这一项，不等于没划 |

`text.font` 是测量时用的字体。UIKit 的真实字体看 `.views.jsonl`；SwiftUI 的文字两处都读不到真实字号和字重，只能看图，`needed_width` 也是按测量字体算的。SwiftUI 的输入框在 `elements` 里可能时有时无（同一份代码见过两种），没列出来不等于没画，以图为准。

## 点击记录

`driven` 有没有点成，`via` 走的哪个入口，`reason` 没点成的原因，`state_changes` 变了的每一项，`unasserted` 没被断言点名的变化。
