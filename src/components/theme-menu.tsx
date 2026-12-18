import { useState } from "react";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { chooseTheme, storedTheme, type Theme, themes } from "@/lib/theme";

/** The theme icon in the top bar. It shows the current choice. */
export function ThemeMenu() {
  const [theme, setTheme] = useState(storedTheme);
  const { label, icon: Icon } = themes[theme];

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={`Theme: ${label}`}
          />
        }
      >
        <Icon aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        <DropdownMenuRadioGroup
          value={theme}
          onValueChange={(next: Theme) => {
            setTheme(next);
            void chooseTheme(next);
          }}
        >
          {Object.entries(themes).map(([value, option]) => (
            <DropdownMenuRadioItem key={value} value={value}>
              <option.icon aria-hidden="true" />
              {option.label}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
