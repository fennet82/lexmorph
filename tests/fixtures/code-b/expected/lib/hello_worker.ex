defmodule MyApp.HelloWorker do
  alias BlaLib.Client

  # hello worker
  def run_hello(hello_count) do
    hello_count + 1
  end
end
