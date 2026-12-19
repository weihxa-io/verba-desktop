<script lang="ts">
  // 图标封装：把旧版 SF Symbols 名称映射到 Lucide 图标（lucide-svelte）。
  import ArrowUp from "lucide-svelte/icons/arrow-up";
  import LibraryBig from "lucide-svelte/icons/library-big";
  import MessagesSquare from "lucide-svelte/icons/messages-square";
  import BarChart3 from "lucide-svelte/icons/bar-chart-3";
  import ChevronDown from "lucide-svelte/icons/chevron-down";
  import TriangleAlert from "lucide-svelte/icons/triangle-alert";
  import Folder from "lucide-svelte/icons/folder";
  import Settings from "lucide-svelte/icons/settings";
  import Globe from "lucide-svelte/icons/globe";
  import Search from "lucide-svelte/icons/search";
  import Paperclip from "lucide-svelte/icons/paperclip";
  import Pencil from "lucide-svelte/icons/pencil";
  import Play from "lucide-svelte/icons/play";
  import Plus from "lucide-svelte/icons/plus";
  import SquarePen from "lucide-svelte/icons/square-pen";
  import SquareStack from "lucide-svelte/icons/square-stack";
  import Square from "lucide-svelte/icons/square";
  import Trash2 from "lucide-svelte/icons/trash-2";
  import Wand2 from "lucide-svelte/icons/wand-2";
  import Wrench from "lucide-svelte/icons/wrench";
  import X from "lucide-svelte/icons/x";
  import Users from "lucide-svelte/icons/users";
  import CircleUser from "lucide-svelte/icons/circle-user";
  import Check from "lucide-svelte/icons/check";
  import Hourglass from "lucide-svelte/icons/hourglass";
  import Circle from "lucide-svelte/icons/circle";
  import Eye from "lucide-svelte/icons/eye";
  import EyeOff from "lucide-svelte/icons/eye-off";
  import Code from "lucide-svelte/icons/code";
  import Server from "lucide-svelte/icons/server";
  import Hammer from "lucide-svelte/icons/hammer";
  import Shield from "lucide-svelte/icons/shield";
  import Workflow from "lucide-svelte/icons/workflow";
  import MessageSquare from "lucide-svelte/icons/message-square";
  import Lightbulb from "lucide-svelte/icons/lightbulb";
  import BarChart2 from "lucide-svelte/icons/bar-chart-2";
  import Brain from "lucide-svelte/icons/brain";
  import Sparkles from "lucide-svelte/icons/sparkles";
  import GraduationCap from "lucide-svelte/icons/graduation-cap";
  import FileText from "lucide-svelte/icons/file-text";
  import SquareArrowDown from "lucide-svelte/icons/square-arrow-down";
  import SquareArrowUp from "lucide-svelte/icons/square-arrow-up";

  export let name: string;
  export let size = 16;
  export let strokeWidth = 1.75;

  const map: Record<string, typeof ArrowUp> = {
    "arrow.up": ArrowUp,
    "books.vertical": LibraryBig,
    "bubble.left.and.bubble.right": MessagesSquare,
    "chart.bar.xaxis": BarChart3,
    "chevron.down": ChevronDown,
    "exclamationmark.triangle": TriangleAlert,
    folder: Folder,
    gear: Settings,
    globe: Globe,
    magnifyingglass: Search,
    "magnifyingglass.circle": Search,
    paperclip: Paperclip,
    pencil: Pencil,
    play: Play,
    plus: Plus,
    "square.and.pencil": SquarePen,
    "square.stack.badge.plus": SquareStack,
    stop: Square,
    trash: Trash2,
    "wand.and.stars": Wand2,
    "wrench.and.screwdriver": Wrench,
    xmark: X,
    "person.2": Users,
    "person.crop.circle": CircleUser,
    checkmark: Check,
    hourglass: Hourglass,
    circle: Circle,
    eye: Eye,
    "eye.slash": EyeOff,
    "chevron.left.forwardslash.chevron.right": Code,
    "server.rack": Server,
    hammer: Hammer,
    shield: Shield,
    "point.3": Workflow,
    "text.bubble": MessageSquare,
    lightbulb: Lightbulb,
    "chart.bar": BarChart2,
    "brain.head.profile": Brain,
    sparkles: Sparkles,
    graduationcap: GraduationCap,
    "doc.text": FileText,
    "square.and.arrow.down": SquareArrowDown,
    "square.and.arrow.up": SquareArrowUp,
  };

  $: Comp = map[name] ?? Circle;
</script>

<svelte:component this={Comp} {size} {strokeWidth} />
