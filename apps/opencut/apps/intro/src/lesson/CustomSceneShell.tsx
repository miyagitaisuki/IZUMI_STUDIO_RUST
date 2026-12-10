import React from "react";
import { AbsoluteFill, useVideoConfig } from "remotion";
import { SHORTS } from "./shorts";
import { DOCK_RIGHT } from "./video-bg";

type ErrorBoundaryProps = {
  sceneId: string;
  children: React.ReactNode;
};

type ErrorBoundaryState = {
  hasError: boolean;
  errorMessage: string;
};

class CustomSceneErrorBoundary extends React.Component<ErrorBoundaryProps, ErrorBoundaryState> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, errorMessage: "" };
  }

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error instanceof Error ? error.message : String(error),
    };
  }

  render() {
    if (this.state.hasError) {
      return (
        <AbsoluteFill
          data-audit-error="custom-scene-crash"
          data-audit-role="text"
          data-scene-id={this.props.sceneId}
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            background: "#fee2e2",
            color: "#991b1b",
            padding: 40,
            fontSize: 32,
            fontWeight: 700,
          }}
        >
          {`CustomScene Error (${this.props.sceneId}): ${this.state.errorMessage}`}
        </AbsoluteFill>
      );
    }
    return this.props.children;
  }
}

export type CustomSceneShellProps = {
  sceneId: string;
  captionSafe?: boolean;
  /** Lớp tối phía sau thẻ; tắt cho cảnh panel nền trong suốt đặt trên video. */
  dim?: boolean;
  /** Nền là shot Blender có nhân vật: ép nội dung 16:9 sang nửa trái. */
  dockLeft?: boolean;
  children: React.ReactNode;
};

/**
 * Wraps every `custom_scene` component with an ErrorBoundary (emits
 * `data-audit-error="custom-scene-crash"` on runtime crash) and enforces
 * 16:9 / 9:16 Shorts safe-zone padding when `captionSafe` is enabled.
 */
export const CustomSceneShell: React.FC<CustomSceneShellProps> = ({
  sceneId,
  captionSafe = true,
  dim = true,
  dockLeft = false,
  children,
}) => {
  const { width, height } = useVideoConfig();
  const isShort = width < height;

  const safeStyle: React.CSSProperties = !captionSafe
    ? { position: "relative", width: "100%", height: "100%" }
    : isShort
      ? {
          position: "relative",
          width: "100%",
          height: "100%",
          boxSizing: "border-box",
          paddingTop: Math.max(SHORTS.coveredTop, Math.round(height * 0.12)),
          paddingBottom: Math.max(SHORTS.coveredBottom, Math.round(height * 0.15)),
          paddingLeft: SHORTS.margin,
          paddingRight: Math.max(SHORTS.coveredRight, Math.round(width * 0.15)),
        }
      : {
          position: "relative",
          width: "100%",
          height: "100%",
          boxSizing: "border-box",
          paddingTop: 36,
          paddingBottom: 265,
          paddingLeft: 60,
          paddingRight: dockLeft ? width - DOCK_RIGHT : 60,
        };

  return (
    <AbsoluteFill data-custom-scene-shell={sceneId}>
      {dim ? <AbsoluteFill
        data-audit-role="backdrop"
        style={{
          inset: 0,
          width: "100%",
          height: "100%",
          background: "rgba(15, 23, 42, 0.54)",
          pointerEvents: "none",
        }}
      /> : null}
      <CustomSceneErrorBoundary sceneId={sceneId}>
        <div style={safeStyle}>{children}</div>
      </CustomSceneErrorBoundary>
    </AbsoluteFill>
  );
};
