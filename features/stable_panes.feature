@PA-I64
Feature: Panes stay still while checks run
  As a developer reading project details during background checks
  I want both panes to keep their layout as progress and controls change
  So that what I am reading or clicking does not move

  Scenario Outline: Progress changes move nothing
    Given background checks are running
    When the checks <transition>
    Then the project list and the details pane stay in place

    Examples:
      | transition              |
      | report more progress    |
      | are paused              |
      | are resumed             |
      | finish                  |
      | stop with an error      |

  Scenario: Larger text keeps the layout steady
    Given the developer uses a larger text size
    When background checks are paused and resumed
    Then the project list and the details pane stay in place
    And every control remains visible
