import { Component, type ErrorInfo, type ReactNode } from "react";

type Props = { children: ReactNode; label?: string };
type State = { error: Error | null };

// React unmounts the entire tree when a render throw reaches the root, which blanks the
// window and discards whatever the cashier had on screen. Wrapping each page keeps a
// failure contained to that page so the rest of the till stays usable.
export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Unhandled UI error", error, info.componentStack);
  }

  private reset = () => this.setState({ error: null });

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const where = this.props.label ? ` in ${this.props.label}` : "";
    return (
      <div className="error-boundary" role="alert">
        <h2>Something went wrong{where}</h2>
        <p>
          The rest of the application is still running. Try again, and if this keeps
          happening restart the app and report the message below.
        </p>
        <pre>{error.message}</pre>
        <div className="error-boundary-actions">
          <button type="button" className="primary-button" onClick={this.reset}>
            Try again
          </button>
          <button
            type="button"
            className="secondary-button"
            onClick={() => window.location.reload()}
          >
            Reload application
          </button>
        </div>
      </div>
    );
  }
}
