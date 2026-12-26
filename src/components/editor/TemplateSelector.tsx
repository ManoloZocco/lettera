import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  FileText, BookOpen, Newspaper, ScrollText, Presentation,
  GraduationCap, X,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { Dialog, DialogTitle } from "@/components/ui/Dialog";

interface Template {
  id: string;
  label: string;
  description: string;
  icon: LucideIcon;
  content: string;
}

interface TemplateSelectorProps {
  visible: boolean;
  onClose: () => void;
  onSelect: (content: string) => void;
}

export function TemplateSelector({ visible, onClose, onSelect }: TemplateSelectorProps) {
  const { t, i18n } = useTranslation();

  const TEMPLATES: Template[] = useMemo(() => [
    {
      id: "blank",
      label: t("templates.blank"),
      description: t("templates.blankDesc"),
      icon: FileText,
      content: "",
    },
    {
      id: "essay",
      label: t("templates.essay"),
      description: t("templates.essayDesc"),
      icon: BookOpen,
      content: t("templates.essayContent"),
    },
    {
      id: "blog",
      label: t("templates.blog"),
      description: t("templates.blogDesc"),
      icon: Newspaper,
      content: t("templates.blogContent"),
    },
    {
      id: "story",
      label: t("templates.story"),
      description: t("templates.storyDesc"),
      icon: ScrollText,
      content: t("templates.storyContent"),
    },
    {
      id: "meeting",
      label: t("templates.meeting"),
      description: t("templates.meetingDesc"),
      icon: Presentation,
      content: t("templates.meetingContent", { date: new Date().toLocaleDateString(i18n.language, { dateStyle: "medium" }) }),
    },
    {
      id: "research",
      label: t("templates.research"),
      description: t("templates.researchDesc"),
      icon: GraduationCap,
      content: t("templates.researchContent"),
    },
  ], [t, i18n.language]);

  const handleSelect = (template: Template) => {
    onSelect(template.content);
    onClose();
  };

  return (
    <Dialog open={visible} onOpenChange={(next) => !next && onClose()} className="max-w-md">
      {/* Header */}
      <div className="flex items-center justify-between px-5 py-3 border-b border-border">
        <DialogTitle>{t("templates.title")}</DialogTitle>
        <Button variant="ghost" size="icon" onClick={onClose} aria-label={t("common.close")}>
          <X size={16} aria-hidden="true" />
        </Button>
      </div>

      {/* Templates grid */}
      <div className="p-4 grid grid-cols-2 gap-2">
        {TEMPLATES.map((template) => (
          <button
            key={template.id}
            onClick={() => handleSelect(template)}
            className="flex items-start gap-3 p-3 rounded-lg border border-border hover:bg-foreground/5 hover:border-primary/30 transition-colors text-left group"
          >
            <template.icon
              aria-hidden="true"
              size={18}
              className="shrink-0 mt-0.5 text-muted-foreground group-hover:text-primary transition-colors"
            />
            <div className="min-w-0">
              <p className="text-xs font-medium text-foreground truncate">
                {template.label}
              </p>
              <p className="text-caption text-muted-foreground mt-0.5 line-clamp-2">
                {template.description}
              </p>
            </div>
          </button>
        ))}
      </div>
    </Dialog>
  );
}
